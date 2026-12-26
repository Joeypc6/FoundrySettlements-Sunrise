//! Drawing the paper windows (hut window, body sheet, colony sheets): MineColonies' wide parchment page
//! (`builder_paper_wide2`, as its hire window uses), the module tabs on its left, the sketched header
//! strip, a scrolling list of rows and the Back/Close buttons. Same contract as the town hall's
//! compose: draw commands and hit rectangles, no engine types.

use super::{C, Cmd, Env, Frame, ListInfo, StockFilter, StockSort, Target};
use crate::core::passions::Passion;
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BAD, BUTTON_H, GOOD, INK, MUTED, OFF, TITLE, strip_step};
use crate::core::ui::list::{ListGeom, Rect, inside};
use crate::core::ui::paper::{PartState, PaperView, Row, RowButton, Tone};
use crate::core::ui::registry::{self, Window};
use crate::core::ui::view::{Txt, View};

/// The window: the tabs (32 wide, overlapping the paper by 12) and the 400 x 244 page.
pub const SIZE: [f32; 2] = [420.0, 244.0];
/// The page's left edge.
pub const PX: f32 = 20.0;
/// The list's rectangle (rows stand 330 wide, the scrollbar column right of it).
pub const LIST: Rect = [PX + 26.0, 46.0, 330.0, 152.0];
/// The Stock tab's list sits below its search & sort toolbar.
pub const STOCK_LIST: Rect = [PX + 26.0, 64.0, 330.0, 134.0];
const TAB: [f32; 2] = [32.0, 26.0];
const TAB_Y: f32 = 10.0;
const TAB_STEP: f32 = 28.0;
const SIDE_TEXTURES: [&str; 6] = ["tab_left_side1", "tab_left_side2", "tab_left_side3", "tab_left_side4", "tab_left_side1", "tab_left_side2"];
/// A button of a row without a lead is this wide; with a lead it is the small one.
const WIDE: f32 = 169.0;
const SMALL: f32 = 86.0;
/// An item row's buttons: the first from the right is wide enough for a word, a second one for "All".
const GOODS_BUTTON: [f32; 2] = [60.0, 40.0];
/// A hint's explanation wraps at this width.
const HINT_W: f32 = 200.0;

/// Line step for wrapped row text.
const LINE_H: f32 = 10.0;
/// The smallest GUI viewport the game scales to.
const MIN_SIZE: [f32; 2] = [320.0, 240.0];
/// A narrow trade row: the goods on one line, the buttons on the next.
const TRADE_NARROW_H: f32 = 36.0;

/// The window on one screen: every rectangle is the 420 x 244 design less what the screen lacks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub size: [f32; 2],
}

impl Page {
    pub const FULL: Page = Page { size: SIZE };

    /// A viewport that isn't known yet (no frame drawn) gets the full design.
    pub fn fitted(viewport: [f32; 2]) -> Page {
        let fit = |i: usize| if viewport[i].is_finite() && viewport[i] > 0.0 { viewport[i].floor().clamp(MIN_SIZE[i], SIZE[i]) } else { SIZE[i] };
        Page { size: [fit(0), fit(1)] }
    }

    pub fn page_w(self) -> f32 {
        self.size[0] - PX
    }

    /// The width between the page's margins.
    pub fn inner_w(self) -> f32 {
        self.page_w() - 52.0
    }

    pub fn footer_y(self) -> f32 {
        self.size[1] - 28.0
    }

    pub fn narrow(self) -> bool {
        self.size[0] < SIZE[0]
    }

    fn shrunk(self, [x, y, w, h]: Rect) -> Rect {
        [x, y, w - (SIZE[0] - self.size[0]), h - (SIZE[1] - self.size[1])]
    }

    /// The list a paper window scrolls.
    pub fn geom(self, p: &PaperView) -> ListGeom {
        ListGeom::fixed(self.shrunk(LIST), f32::from(p.row_h), p.rows.len())
    }

    /// The list the Stock tab scrolls (below its search & sort toolbar).
    pub fn stock_geom(self, p: &PaperView) -> ListGeom {
        ListGeom::fixed(self.shrunk(STOCK_LIST), f32::from(p.row_h), p.rows.len())
    }
}

fn colour(t: Tone) -> u32 {
    match t {
        Tone::Ink => INK,
        Tone::Muted => MUTED,
        Tone::Good => GOOD,
        Tone::Bad => BAD,
        Tone::Off => OFF,
        Tone::Title => TITLE,
    }
}

/// The vanilla language file's own code (`tur_TR`): no mod language file carries it.
pub const LANGUAGE_CODE: &str = "language.code";

/// A list entry starts with a capital (the part and material names are written to stand mid-sentence).
fn capital(s: &str, turkic: bool) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |first| match first {
        'i' if turkic => std::iter::once('İ').chain(chars).collect(),
        _ => first.to_uppercase().chain(chars).collect(),
    })
}

fn turkic(env: &Env) -> bool {
    (env.tr)(LANGUAGE_CODE).is_some_and(|code| code.starts_with("tur_") || code.starts_with("aze_"))
}

/// Case folding for the stock search and sort: `İ` is an `i`, and in Turkic text `I` is a `ı`.
fn fold(s: &str, turkic: bool) -> String {
    s.chars().map(|c| match c { 'İ' => 'i', 'I' if turkic => 'ı', c => c }).collect::<String>().to_lowercase()
}

pub fn compose(view: &View, p: &PaperView, scroll: usize, page: Page, env: &Env) -> Frame {
    let window = view.body.strip();
    // The colony sheets have their own action ids, so a press made on one can't land on a hut or a body sheet.
    let (tab_act, row_act) = if window == Some(Window::Colony) { (Act::SheetTab, Act::SheetRow) } else { (Act::PaperTab, Act::PaperRow) };
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), extra_tabs: view.extra_tabs.clone(), scroll: 0 };
    let base_h = f32::from(p.row_h);
    let list_rect = page.geom(p).rect;
    let heights: Vec<f32> = p.rows.iter().map(|row| c.paper_row_height(row, list_rect[2], base_h)).collect();
    let geom = ListGeom::variable(list_rect, base_h, heights);
    let scroll = geom.clamp(scroll as i64);
    c.scroll = scroll as u16;
    c.paper_page_on(page, window, view.hidden_tabs, p.tab, tab_act, &p.title);
    c.paper_sub(page, &p.sub);
    for row in geom.window(scroll) {
        if let Some(r) = geom.row_rect(row, scroll) {
            let first_hit = c.hits.len();
            c.list_row(&p.rows[row], (row_act, row), r, geom.row_height(row));
            if p.offer_base != 0 {
                let offer = p.offer_base + row as u32;
                for hit in &mut c.hits[first_hit..] {
                    if let Target::Send(id) = hit.target && id.act == Act::PaperRow {
                        hit.target = Target::Send(crate::core::ui::ids::Id::new(Act::CargoOffer, (offer & 0xfff) as u16).with_scroll((offer >> 12) as u16).with_right(id.right));
                    }
                }
            }
        }
    }
    c.paper_footer_on(page, p.back);
    let list: Option<ListInfo> = c.scrollbar(geom, scroll);
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        let lines = c.tip_lines(&tip);
        c.cmds.push(Cmd::Tooltip(lines));
    }
    Frame { size: page.size, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}

pub fn compose_stock(view: &View, p: &PaperView, scroll: usize, filter: StockFilter<'_>, page: Page, env: &Env) -> Frame {
    let turkic = turkic(env);
    let query = fold(filter.query.trim(), turkic);
    let id_query = fold(filter.query.trim(), false);
    let mut visible: Vec<Row> = Vec::new();
    let mut section_header: Option<Row> = None;
    let mut section_goods: Vec<(String, Row)> = Vec::new();
    let flush = |header: &mut Option<Row>, goods: &mut Vec<(String, Row)>, out: &mut Vec<Row>| {
        if filter.sort == StockSort::Name {
            goods.sort_by(|a, b| a.0.cmp(&b.0));
        }
        if !goods.is_empty() {
            if let Some(h) = header.take() {
                out.push(h);
            }
            out.extend(goods.drain(..).map(|(_, r)| r));
        } else {
            *header = None;
        }
    };
    for row in &p.rows {
        match row {
            Row::Header(_) => {
                flush(&mut section_header, &mut section_goods, &mut visible);
                section_header = Some(row.clone());
            }
            Row::Goods { icon, title, sub, .. } => {
                // Untranslated text is English, so it and its query fold without the Turkic `I`.
                let folded = |t: &Txt| {
                    let translated = t.translated(env.tr);
                    (fold(&t.render(env.tr), turkic && translated), if translated { &query } else { &id_query })
                };
                let (name, name_query) = folded(title);
                if !query.is_empty() {
                    let (sub, sub_query) = folded(sub);
                    let matches = name.contains(name_query.as_str())
                        || icon.to_lowercase().contains(&id_query)
                        || sub.contains(sub_query.as_str());
                    if !matches {
                        continue;
                    }
                }
                section_goods.push((name, row.clone()));
            }
            _ => {
                flush(&mut section_header, &mut section_goods, &mut visible);
                if query.is_empty() {
                    visible.push(row.clone());
                }
            }
        }
    }
    flush(&mut section_header, &mut section_goods, &mut visible);
    if visible.is_empty() && !query.is_empty() {
        visible.push(Row::text(Txt::key("ui.foundry_settlements.stock_no_match"), Tone::Muted));
    }

    let window = view.body.strip();
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), extra_tabs: view.extra_tabs.clone(), scroll: 0 };
    let base_h = f32::from(p.row_h);
    let list_rect = page.stock_geom(p).rect;
    let heights: Vec<f32> = visible.iter().map(|row| c.paper_row_height(row, list_rect[2], base_h)).collect();
    let geom = ListGeom::variable(list_rect, base_h, heights);
    let scroll = geom.clamp(scroll as i64);
    c.scroll = scroll as u16;
    c.paper_page_on(page, window, view.hidden_tabs, p.tab, Act::SheetTab, &p.title);
    c.paper_sub(page, &p.sub);

    // Paper-style search box and sort toggle above the list.
    let sort_label = match filter.sort {
        StockSort::Count => c.key("ui.foundry_settlements.stock_sort_count"),
        StockSort::Name => c.key("ui.foundry_settlements.stock_sort_name"),
    };
    let sort_w = (c.w(&sort_label) + 10.0).ceil().max(104.0).min(180.0).min(list_rect[2] - 84.0);
    let search_w = (list_rect[2] - sort_w - 4.0).max(80.0);
    let search_rect: Rect = [PX + 26.0, 44.0, search_w, 16.0];
    let border = if filter.focused { 0xFF5A3E1B } else { 0x60000000 };
    c.fill(search_rect, border);
    c.fill([search_rect[0] + 1.0, search_rect[1] + 1.0, search_rect[2] - 2.0, search_rect[3] - 2.0], 0xFFF4E8CE);
    let text_w = if filter.query.is_empty() { search_rect[2] - 8.0 } else { search_rect[2] - 22.0 };
    if filter.query.is_empty() && !filter.focused {
        let placeholder = c.key("ui.foundry_settlements.stock_search");
        c.fit(&placeholder, search_rect[0] + 4.0, search_rect[1] + 4.0, text_w, MUTED);
    } else {
        let shown = if filter.focused { format!("{}_", filter.query) } else { filter.query.to_owned() };
        c.fit(&shown, search_rect[0] + 4.0, search_rect[1] + 4.0, text_w, INK);
    }
    c.hit(search_rect, Target::StockSearch, true, None);
    if !filter.query.is_empty() {
        let clear_rect: Rect = [search_rect[0] + search_rect[2] - 15.0, search_rect[1] + 1.0, 14.0, 14.0];
        c.center("x", clear_rect[0], clear_rect[2], clear_rect[1] + 3.0, MUTED, false);
        c.hit(clear_rect, Target::StockClear, true, None);
    }
    let sort_rect: Rect = [PX + 26.0 + search_w + 4.0, 44.0, sort_w, 16.0];
    c.small_button(sort_rect, &sort_label, true, Target::StockSort, None, false);

    for row in geom.window(scroll) {
        if let Some(r) = geom.row_rect(row, scroll) {
            c.list_row(&visible[row], (Act::SheetRow, row), r, geom.row_height(row));
        }
    }
    c.paper_footer_on(page, p.back);
    let list: Option<ListInfo> = c.scrollbar(geom, scroll);
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        let lines = c.tip_lines(&tip);
        c.cmds.push(Cmd::Tooltip(lines));
    }
    Frame { size: page.size, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}

impl C<'_> {
    // English text (literals, an untranslated item) never takes the viewer's Turkic casing.
    fn capital(&self, t: &Txt) -> String {
        capital(&self.txt(t), t.translated(self.env.tr) && turkic(self.env))
    }

    /// The page, its side tabs and the sketched header strip with the title.
    pub(super) fn paper_page(&mut self, window: Option<Window>, hidden: u32, tab: u8, tab_act: Act, title: &Txt) {
        self.paper_page_on(Page::FULL, window, hidden, tab, tab_act, title);
    }

    pub(super) fn paper_page_on(&mut self, page: Page, window: Option<Window>, hidden: u32, tab: u8, tab_act: Act, title: &Txt) {
        let strip_w = page.page_w() - 54.0;
        self.sprite("builder_paper_wide2", [PX, 0.0, page.page_w(), page.size[1]]);
        if let Some(window) = window {
            self.paper_tabs(window, hidden, tab, tab_act, page.size[1]);
        }
        self.sprite("builder_sketch_left", [PX + 24.0, 12.0, 6.0, 15.0]);
        self.sprite("builder_sketch_center", [PX + 30.0, 12.0, strip_w, 15.0]);
        self.sprite("builder_sketch_right", [PX + 30.0 + strip_w, 12.0, 6.0, 15.0]);
        let title = self.txt(title);
        self.center(&title, PX + 30.0, strip_w, 16.0, TITLE, false);
    }

    /// The line under the header; a cut one says the whole under the pointer.
    fn paper_sub(&mut self, page: Page, sub: &Txt) {
        let strip_w = page.page_w() - 54.0;
        let sub = self.txt(sub);
        self.center(&sub, PX + 30.0, strip_w, 32.0, MUTED, false);
        if self.w(&sub) > strip_w {
            self.info([PX + 30.0, 32.0, strip_w, 8.0], sub);
        }
    }

    pub(super) fn paper_footer(&mut self, back: bool) {
        self.paper_footer_on(Page::FULL, back);
    }

    pub(super) fn paper_footer_on(&mut self, page: Page, back: bool) {
        let y = page.footer_y();
        if back {
            let label = self.key("screen.foundry_settlements.back");
            let target = Target::Send(self.id(Act::Back, 0));
            self.small_button([PX + 24.0, y, SMALL, BUTTON_H], &label, true, target, None, false);
        }
        let label = self.key("screen.foundry_settlements.close");
        let target = Target::Send(self.id(Act::Close, 0));
        self.small_button([PX + page.page_w() - 24.0 - SMALL, y, SMALL, BUTTON_H], &label, true, target, None, false);
    }

    fn paper_tabs(&mut self, window: Window, hidden: u32, current: u8, act: Act, bottom: f32) {
        let base = registry::tabs(window).len();
        // Only the tabs that show take room.
        let shown = registry::shown(window, hidden).count() + self.extra_tabs.len();
        let step = strip_step(shown, TAB_STEP, TAB_Y, TAB[1], bottom);
        let h = step.min(TAB[1]);
        let icon_s = (h - 6.0).min(20.0);
        let mut strip: Vec<_> = registry::shown(window, hidden).map(|(slot, tab)| (tab.order, slot, tab.icon.to_owned(), Txt::key(tab.title))).collect();
        strip.extend(self.extra_tabs.iter().enumerate().map(|(i, tab)| (tab.order, (base + i) as u8, tab.icon.clone(), tab.title.clone())));
        strip.sort_by_key(|tab| tab.0);
        for (i, (_, slot, icon, title)) in strip.into_iter().enumerate() {
            let y = TAB_Y + step * i as f32;
            // The page's tab sticks out of the page; the open one is drawn pushed in.
            let x = if current == slot { 6.0 } else { 0.0 };
            let rect = [x, y, TAB[0], h];
            self.sprite(SIDE_TEXTURES[i % SIDE_TEXTURES.len()], rect);
            self.sprite(&icon, [x + 5.0 + (20.0 - icon_s) / 2.0, y + (h - icon_s) / 2.0, icon_s, icon_s]);
            if current != slot && self.hovered(rect) {
                self.fill(rect, 0x30FFFFFF);
            }
            let tip = Some(self.txt(&title));
            let target = Target::Send(self.id(act, u16::from(slot)));
            self.hit(rect, target, true, tip);
        }
    }

    /// A button that keeps its own reason as the tooltip when it is disabled (the town hall's
    /// buttons only say "no rights").
    pub(super) fn small_button(&mut self, rect: Rect, label: &str, enabled: bool, target: Target, tip: Option<String>, marked: bool) {
        let refused = (!enabled).then(|| tip.clone().unwrap_or_else(|| self.key("ui.foundry_settlements.no_rights")));
        self.button_unless(rect, label, refused, target, tip, marked);
    }

    fn lines_h(lines: usize, base_h: f32) -> f32 {
        if lines <= 1 { base_h } else { base_h.max(lines as f32 * LINE_H + 4.0) }
    }

    fn button_box(&self, label: &str, min_w: f32, max_w: f32) -> (f32, f32) {
        let needed = (self.w(label) + 10.0).ceil();
        if needed <= max_w {
            (needed.max(min_w), BUTTON_H)
        } else {
            let lines = self.wrap(label, (max_w - 4.0).max(16.0)).len().max(2);
            (max_w, (lines as f32 * 9.0 + 7.0).max(BUTTON_H))
        }
    }

    fn draw_lines(&mut self, lines: &[String], x: f32, y: f32, h: f32, argb: u32) {
        if lines.len() <= 1 {
            if let Some(line) = lines.first() {
                let ty = y + ((h - 8.0) / 2.0).floor();
                self.text(line, x, ty, argb, false);
            }
        } else {
            for (i, line) in lines.iter().enumerate() {
                self.text(line, x, y + 2.0 + i as f32 * LINE_H, argb, false);
            }
        }
    }

    pub(super) fn paper_row_height(&self, row: &Row, w: f32, base_h: f32) -> f32 {
        match row {
            Row::Header(t) => Self::lines_h(self.wrap(&self.txt(t), w).len(), base_h),
            Row::Text { text, .. } => Self::lines_h(self.wrap(&self.txt(text), w - 4.0).len(), base_h),
            Row::Pair { left, right, .. } => {
                let (l, rt) = (self.capital(left), self.txt(right));
                let (lw, rw, avail) = (self.w(&l), self.w(&rt), w - 4.0);
                if rt.is_empty() || lw + 10.0 + rw <= avail {
                    base_h
                } else if lw <= avail * 0.5 {
                    let rlines = self.wrap(&rt, (avail - lw - 10.0).max(40.0)).len();
                    Self::lines_h(rlines, base_h)
                } else {
                    let total = self.wrap(&l, avail).len().max(1) + self.wrap(&rt, avail).len().max(1);
                    Self::lines_h(total, base_h)
                }
            }
            Row::Meter { label, value, .. } => {
                let (s, v) = (self.txt(label), self.txt(value));
                let (lw, vw) = (self.w(&s), self.w(&v));
                if (lw <= 100.0 && vw <= w - 232.0) || lw + vw + 72.0 <= w - 4.0 {
                    base_h
                } else {
                    let top_lines = if lw + 10.0 + vw <= w - 4.0 {
                        1
                    } else {
                        self.wrap(&s, w - 4.0).len().max(1) + self.wrap(&v, w - 4.0).len().max(1)
                    };
                    base_h.max(top_lines as f32 * LINE_H + 14.0)
                }
            }
            Row::Part { label, depth, state, note, .. } => {
                let indent = f32::from((*depth).min(4)) * 9.0;
                let llines = self.wrap(&self.capital(label), (120.0 - indent).max(30.0)).len();
                let nlines = if matches!(state, PartState::Fitted) {
                    let item = note.as_ref().map(|n| self.txt(n)).unwrap_or_default();
                    let s = self.txt(&Txt::Key { key: "ui.foundry_settlements.body_part_fitted".into(), args: vec![Txt::lit(item)] });
                    self.wrap(&s, part_note_w(w)).len() + usize::from(part_note_below(w))
                } else {
                    1
                };
                Self::lines_h(llines.max(nlines), base_h)
            }
            Row::Item { title, sub, .. } => {
                let (t, s) = (self.txt(title), self.txt(sub));
                let tlines = self.wrap(&t, w - 4.0).len().max(1);
                let slines = if s.is_empty() { 0 } else { self.wrap(&s, w - 4.0).len().max(1) };
                base_h.max((tlines + slines) as f32 * LINE_H + 5.0)
            }
            Row::Button { lead, label, .. } => {
                let label = self.txt(label);
                match lead {
                    None => {
                        let (_, bh) = self.button_box(&label, WIDE, w);
                        base_h.max(bh + 2.0)
                    }
                    Some(lead) => {
                        let s = self.txt(lead);
                        let needed_bw = (self.w(&label) + 10.0).ceil().max(SMALL);
                        if needed_bw <= w * 0.55 {
                            let llines = self.wrap(&s, (w - needed_bw - 10.0).max(40.0)).len();
                            Self::lines_h(llines, base_h).max(BUTTON_H + 2.0)
                        } else {
                            let llines = self.wrap(&s, w - 4.0).len().max(1);
                            let (_, bh) = self.button_box(&label, SMALL, w);
                            base_h.max(llines as f32 * LINE_H + 4.0 + bh + 2.0)
                        }
                    }
                }
            }
            Row::Skill { name, prio, .. } => {
                if w < LIST[2] {
                    let nlines = self.wrap(&self.txt(name), w - self.prio_box_w(*prio) - 8.0).len().max(1);
                    base_h.max((nlines + 1) as f32 * LINE_H + 4.0)
                } else {
                    Self::lines_h(self.wrap(&self.txt(name), 130.0).len(), base_h)
                }
            }
            Row::Goods { title, sub, value, buttons, .. } => {
                let fit = self.goods_fit(w, value, buttons);
                let (cap, s) = (self.capital(title), self.txt(sub));
                let tlines = self.wrap(&cap, fit.text_w).len().max(1);
                let slines = if s.is_empty() { 0 } else { self.wrap(&s, fit.text_w).len().max(1) };
                if let Some(below) = fit.below {
                    let controls = below.spots.last().map_or(0, |spot| spot.0 + 1);
                    base_h.max(goods_text_h(tlines + slines) + controls as f32 * (BUTTON_H + 1.0) + 1.0)
                } else if tlines + slines <= 2 {
                    base_h
                } else {
                    base_h.max((tlines + slines) as f32 * LINE_H + 4.0)
                }
            }
            Row::Hint { text, .. } => Self::lines_h(self.wrap(&self.txt(text), w - 4.0).len(), base_h),
            Row::Trade { .. } => if w < LIST[2] { base_h.max(TRADE_NARROW_H) } else { base_h },
            Row::Build { title, cost, lock, .. } => {
                if w < LIST[2] {
                    let lines: usize = [Some(title), Some(cost), lock.as_ref()].into_iter().flatten().map(|t| self.wrap(&self.txt(t), w - 26.0).len()).sum();
                    base_h.max(lines as f32 * 9.0 + 3.0)
                } else {
                    base_h
                }
            }
            Row::PlacedOrder { title, sub, .. } => {
                let text_w = self.placed_order_text_w(w);
                let lines = self.wrap(&self.txt(title), text_w).len() + self.wrap(&self.txt(sub), text_w).len();
                if lines <= 2 { base_h } else { base_h.max(lines as f32 * LINE_H + 4.0) }
            }
        }
    }

    fn prio_label(&self, prio: u8) -> String {
        if prio == 0 {
            self.key("screen.foundry_settlements.priority_off")
        } else {
            Txt::Key { key: "ui.foundry_settlements.body_prio".into(), args: vec![Txt::lit(prio.to_string())] }.render(self.env.tr)
        }
    }

    fn prio_box_w(&self, prio: u8) -> f32 {
        (self.w(&self.prio_label(prio)) + 8.0).ceil().max(84.0)
    }

    fn cancel_w(&self) -> f32 {
        (self.w(&self.key("ui.foundry_settlements.build_cancel")) + 10.0).ceil().max(50.0)
    }

    /// What a placed order's texts may take: the priority arrows and Cancel stand right of them.
    fn placed_order_text_w(&self, w: f32) -> f32 {
        w - self.cancel_w() - 62.0
    }

    /// Where a goods row's controls go: beside the text while it keeps 40 px, else on lines below it.
    fn goods_fit(&self, w: f32, value: &Txt, buttons: &[RowButton]) -> GoodsFit {
        let widths: Vec<f32> = buttons.iter().enumerate().map(|(i, b)| (self.w(&self.txt(&b.label)) + 10.0).ceil().max(GOODS_BUTTON[i.min(1)])).collect();
        let value = self.txt(value);
        let value_w = if value.is_empty() { 0.0 } else { self.w(&value) };
        let value_room = if value.is_empty() { 0.0 } else { value_w + 8.0 };
        let beside = w - widths.iter().map(|b| b + 2.0).sum::<f32>() - value_room - 26.0;
        if beside >= 40.0 || widths.is_empty() {
            return GoodsFit { widths, text_w: beside.max(40.0), below: None };
        }
        let value_beside = w - value_room - 26.0 >= 40.0;
        let text_w = if value_beside { w - value_room - 26.0 } else { w - 26.0 };
        // Right to left, the first button rightmost; what doesn't fit starts the next line.
        let mut spots = Vec::new();
        let (mut line, mut right) = (0, w);
        for &item in widths.iter().chain((!value_beside && !value.is_empty()).then_some(&value_w)) {
            if right - item < 0.0 && right < w {
                line += 1;
                right = w;
            }
            right -= item;
            spots.push((line, right.max(0.0)));
            right -= 2.0;
        }
        GoodsFit { widths, text_w, below: Some(Below { spots }) }
    }

    /// One row of a scrolling list; a row taller than the list is cut off at the list's bottom.
    pub(super) fn list_row(&mut self, row: &Row, index: (Act, usize), r: Rect, full_h: f32) {
        let (first_cmd, first_hit) = (self.cmds.len(), self.hits.len());
        self.paper_row(row, index, r, index.1 % 2 == 1);
        if r[3] < full_h {
            self.clip_below(first_cmd, first_hit, r[1] + r[3]);
        }
    }

    fn clip_below(&mut self, first_cmd: usize, first_hit: usize, bottom: f32) {
        let drawn = self.cmds.split_off(first_cmd);
        self.cmds.extend(drawn.into_iter().filter_map(|cmd| match cmd {
            Cmd::Fill { rect: [x, y, w, h], argb } => (y < bottom).then(|| Cmd::Fill { rect: [x, y, w, h.min(bottom - y)], argb }),
            Cmd::Sprite { ref dst, .. } if dst[1] + dst[3] > bottom => None,
            Cmd::Text { at, .. } if at[1] + 8.0 > bottom => None,
            Cmd::Item { at, size, .. } if at[1] + size > bottom => None,
            other => Some(other),
        }));
        let hits = self.hits.split_off(first_hit);
        self.hits.extend(hits.into_iter().filter(|h| h.rect[1] + h.rect[3] <= bottom));
    }

    fn row_hover(&mut self, r: Rect, (action, row): (Act, usize), act: bool, tip: Option<String>) {
        let target = Target::Send(self.id(action, row as u16));
        if act && self.hovered(r) {
            self.fill([r[0], r[1], r[2], r[3] - 1.0], 0x30FFFFFF);
        }
        let tip = if act { tip } else { Some(self.key("ui.foundry_settlements.no_rights")) };
        self.hit(r, target, act, tip);
    }

    fn paper_row(&mut self, row: &Row, index: (Act, usize), r: Rect, stripe: bool) {
        let [x, y, w, h] = r;
        let ty = y + ((h - 8.0) / 2.0).floor();
        if stripe && !matches!(row, Row::Header(_) | Row::Button { .. }) {
            self.fill([x, y, w, h], 0x0C000000);
        }
        match row {
            Row::Header(t) => {
                let s = self.txt(t);
                let lines = self.wrap(&s, w);
                self.draw_lines(&lines, x, y, h, TITLE);
                self.fill([x, y + h - 2.0, w, 1.0], 0x40000000);
            }
            Row::Text { text, tone } => {
                let s = self.txt(text);
                let lines = self.wrap(&s, w - 4.0);
                self.draw_lines(&lines, x + 2.0, y, h, colour(*tone));
            }
            Row::Pair { left, right, tone } => {
                let (l, rt) = (self.capital(left), self.txt(right));
                let (lw, rw, avail) = (self.w(&l), self.w(&rt), w - 4.0);
                if rt.is_empty() || lw + 10.0 + rw <= avail {
                    self.text(&l, x + 2.0, ty, INK, false);
                    self.right(&rt, x + w - 2.0, ty, colour(*tone));
                } else if lw <= avail * 0.5 {
                    let rlines = self.wrap(&rt, (avail - lw - 10.0).max(40.0));
                    self.text(&l, x + 2.0, y + 2.0, INK, false);
                    for (i, line) in rlines.iter().enumerate() {
                        self.right(line, x + w - 2.0, y + 2.0 + i as f32 * LINE_H, colour(*tone));
                    }
                } else {
                    let llines = self.wrap(&l, avail);
                    let rlines = self.wrap(&rt, avail);
                    for (i, line) in llines.iter().enumerate() {
                        self.text(line, x + 2.0, y + 2.0 + i as f32 * LINE_H, INK, false);
                    }
                    let ry = y + 2.0 + llines.len().max(1) as f32 * LINE_H;
                    for (i, line) in rlines.iter().enumerate() {
                        self.right(line, x + w - 2.0, ry + i as f32 * LINE_H, colour(*tone));
                    }
                }
            }
            Row::Meter { label, value, pct, tone } => {
                let (s, v) = (self.txt(label), self.txt(value));
                let (lw, vw) = (self.w(&s), self.w(&v));
                let c = match tone {
                    Tone::Bad => BAD,
                    Tone::Good => GOOD,
                    _ => 0xFF3A6EA5,
                };
                if lw <= 100.0 && vw <= w - 232.0 {
                    self.text(&s, x + 2.0, ty, INK, false);
                    self.bar([x + 106.0, y + ((h - 9.0) / 2.0).floor(), 120.0, 9.0], f32::from(*pct) / 100.0, c);
                    self.right(&v, x + w - 2.0, ty, colour(*tone));
                } else if lw + vw + 72.0 <= w - 4.0 {
                    self.text(&s, x + 2.0, ty, INK, false);
                    let bx = x + 2.0 + lw + 6.0;
                    let bw = (w - 4.0 - lw - vw - 12.0).min(120.0);
                    self.bar([bx, y + ((h - 9.0) / 2.0).floor(), bw, 9.0], f32::from(*pct) / 100.0, c);
                    self.right(&v, x + w - 2.0, ty, colour(*tone));
                } else {
                    let mut cur_y = y + 2.0;
                    if lw + 10.0 + vw <= w - 4.0 {
                        self.text(&s, x + 2.0, cur_y, INK, false);
                        self.right(&v, x + w - 2.0, cur_y, colour(*tone));
                        cur_y += LINE_H;
                    } else {
                        for line in self.wrap(&s, w - 4.0) {
                            self.text(&line, x + 2.0, cur_y, INK, false);
                            cur_y += LINE_H;
                        }
                        for line in self.wrap(&v, w - 4.0) {
                            self.right(&line, x + w - 2.0, cur_y, colour(*tone));
                            cur_y += LINE_H;
                        }
                    }
                    self.bar([x + 2.0, cur_y + 1.0, (w - 4.0).min(160.0), 9.0], f32::from(*pct) / 100.0, c);
                }
            }
            Row::Part { label, depth, pct, state, note, act } => {
                let tip = Some(self.key("ui.foundry_settlements.body_part_tip"));
                self.row_hover(r, index, *act, tip);
                let indent = f32::from((*depth).min(4)) * 9.0;
                let s = self.capital(label);
                let ink = if matches!(state, PartState::Missing) { OFF } else { INK };
                let llines = self.wrap(&s, (120.0 - indent).max(30.0));
                let first_y = if llines.len() <= 1 && h <= 18.0 { ty } else { y + 2.0 };
                for (i, line) in llines.iter().enumerate() {
                    self.text(line, x + 2.0 + indent, first_y + i as f32 * LINE_H, ink, false);
                }
                if !matches!(state, PartState::Missing) {
                    let tone = if *pct <= 33 { BAD } else if *pct <= 66 { 0xFFB8860B } else { GOOD };
                    self.bar([x + 126.0, first_y, 50.0, 7.0], f32::from(*pct) / 100.0, tone);
                    self.text(&format!("{pct}%"), x + 180.0, first_y, INK, false);
                }
                match state {
                    PartState::Missing => {
                        let s = self.key("ui.foundry_settlements.body_part_missing");
                        self.text(&s, x + 126.0, first_y, BAD, false);
                    }
                    PartState::Fitted => {
                        let item = note.as_ref().map(|n| self.txt(n)).unwrap_or_default();
                        let s = Txt::Key { key: "ui.foundry_settlements.body_part_fitted".into(), args: vec![Txt::lit(item)] };
                        let s = self.txt(&s);
                        let (nx, ny) = if part_note_below(w) { (x + 126.0, first_y + LINE_H) } else { (x + 210.0, first_y) };
                        for (i, line) in self.wrap(&s, part_note_w(w)).iter().enumerate() {
                            self.text(line, nx, ny + i as f32 * LINE_H, 0xFF3A6EA5, false);
                        }
                    }
                    PartState::Natural => {}
                }
            }
            Row::Item { title, sub, tone, act } => {
                let (t, s) = (self.txt(title), self.txt(sub));
                self.row_hover(r, index, *act, None);
                let tlines = self.wrap(&t, w - 4.0);
                let mut cur_y = y + 3.0;
                for line in &tlines {
                    self.text(line, x + 2.0, cur_y, INK, false);
                    cur_y += LINE_H;
                }
                if tlines.is_empty() {
                    cur_y += LINE_H;
                }
                for line in self.wrap(&s, w - 4.0) {
                    self.text(&line, x + 2.0, cur_y, colour(*tone), false);
                    cur_y += LINE_H;
                }
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
            Row::Button { lead, label, tip, enabled, marked } => {
                let label = self.txt(label);
                let tip = tip.as_ref().map(|t| self.txt(t));
                let target = Target::Send(self.id(index.0, index.1 as u16));
                match lead {
                    Some(lead) => {
                        let s = self.txt(lead);
                        let needed_bw = (self.w(&label) + 10.0).ceil().max(SMALL);
                        if needed_bw <= w * 0.55 {
                            let llines = self.wrap(&s, (w - needed_bw - 10.0).max(40.0));
                            self.draw_lines(&llines, x + 2.0, y, h, INK);
                            let by = y + ((h - BUTTON_H) / 2.0).floor();
                            self.small_button([x + w - needed_bw, by, needed_bw, BUTTON_H], &label, *enabled, target, tip, *marked);
                        } else {
                            let llines = self.wrap(&s, w - 4.0);
                            for (i, line) in llines.iter().enumerate() {
                                self.text(line, x + 2.0, y + 2.0 + i as f32 * LINE_H, INK, false);
                            }
                            let (bw, bh) = self.button_box(&label, SMALL, w);
                            let by = y + 2.0 + llines.len().max(1) as f32 * LINE_H + 2.0;
                            self.small_button([x, by, bw, bh], &label, *enabled, target, tip, *marked);
                        }
                    }
                    None => {
                        let (bw, bh) = self.button_box(&label, WIDE, w);
                        let by = y + ((h - bh) / 2.0).floor();
                        self.small_button([x, by, bw, bh], &label, *enabled, target, tip, *marked);
                    }
                }
            }
            Row::Skill { name, level, prio, xp, act, passion, why } => {
                let (flame, flame_w) = match passion {
                    Passion::None => (None, 0.0),
                    Passion::Interested => (Some("flame"), 7.0),
                    Passion::Burning => (Some("flame_burning"), 11.0),
                };
                let hover = *act && self.hovered(r);
                if hover {
                    self.fill([r[0], r[1], r[2], r[3] - 1.0], 0x30FFFFFF);
                }
                let tip = if *act { Some(self.key("ui.foundry_settlements.body_skill_tip")) } else { why.as_ref().map(|t| self.txt(t)) };
                self.hit(r, Target::Send(self.id(index.0, index.1 as u16)), *act, tip);
                let s = self.txt(name);
                let lv = Txt::Key { key: "ui.foundry_settlements.body_skill_level".into(), args: vec![Txt::lit(level.to_string())] };
                let lv = self.txt(&lv);
                let label = self.prio_label(*prio);
                let box_w = self.prio_box_w(*prio);
                if w < LIST[2] {
                    let mut cur_y = y + 2.0;
                    for line in self.wrap(&s, w - box_w - 8.0) {
                        self.text(&line, x + 2.0, cur_y, INK, false);
                        cur_y += LINE_H;
                    }
                    self.text(&lv, x + 2.0, cur_y, INK, false);
                    let mut xp_x = x + 2.0 + self.w(&lv) + 8.0;
                    if let Some(flame) = flame {
                        self.sprite(flame, [xp_x - 5.0, cur_y - 1.0, flame_w, 9.0]);
                        xp_x += flame_w + 1.0;
                    }
                    self.text(&format!("{xp} xp"), xp_x, cur_y, MUTED, false);
                } else {
                    let nlines = self.wrap(&s, 130.0);
                    self.draw_lines(&nlines, x + 2.0, y, h, INK);
                    self.text(&lv, x + 140.0, ty, INK, false);
                    let after_lv = x + 143.0 + self.w(&lv);
                    if let Some(flame) = flame {
                        self.sprite(flame, [after_lv, ty - 1.0, flame_w, 9.0]);
                    }
                    self.text(&format!("{xp} xp"), (x + 190.0).max(after_lv + flame_w + 2.0), ty, MUTED, false);
                }
                let box_ = [x + w - box_w, y + 1.0, box_w, h - 2.0];
                self.fill(box_, if *prio == 0 { 0x20000000 } else { 0x40FFD36B });
                self.center(&label, box_[0], box_[2], ty, if *prio == 0 { OFF } else { INK }, false);
            }
            Row::Goods { icon, title, sub, value, tone, buttons, tip } => {
                let fit = self.goods_fit(w, value, buttons);
                let tx = x + 22.0;
                let cap = self.capital(title);
                let s = self.txt(sub);
                let tlines = self.wrap(&cap, fit.text_w);
                let slines = if s.is_empty() { Vec::new() } else { self.wrap(&s, fit.text_w) };
                let total = tlines.len().max(1) + slines.len();
                let text_h = if fit.below.is_some() { goods_text_h(total) } else { h };
                if !icon.is_empty() {
                    self.cmds.push(Cmd::Item { item: icon.clone(), at: [x + 2.0, y + ((text_h - 16.0) / 2.0).floor()], size: 16.0 });
                }
                // The buttons from the right edge, the first one rightmost.
                let by = y + ((h - BUTTON_H) / 2.0).floor();
                let line_y = |line: usize| y + text_h + line as f32 * (BUTTON_H + 1.0);
                let mut right = x + w;
                for (i, (b, &bw)) in buttons.iter().zip(&fit.widths).enumerate() {
                    let (bx, by) = match &fit.below {
                        Some(below) => (x + below.spots[i].1, line_y(below.spots[i].0)),
                        None => {
                            right -= bw;
                            let bx = right;
                            right -= 2.0;
                            (bx, by)
                        }
                    };
                    let label = self.txt(&b.label);
                    let tip = b.tip.as_ref().map(|t| self.txt(t));
                    let id = self.id(index.0, index.1 as u16).with_right(b.right);
                    self.small_button([bx, by, bw, BUTTON_H], &label, b.enabled, Target::Send(id), tip, b.marked);
                }
                let value = self.txt(value);
                if !value.is_empty() {
                    match fit.below.as_ref().and_then(|below| below.spots.get(buttons.len())) {
                        Some(&(line, vx)) => self.text(&value, x + vx, line_y(line) + 4.0, INK, false),
                        None => {
                            let vy = if fit.below.is_some() { y + ((text_h - 8.0) / 2.0).floor() } else { ty };
                            let vw = self.w(&value);
                            self.right(&value, right - 4.0, vy, INK);
                            right -= vw + 8.0;
                        }
                    }
                }
                let row_tip = tip.as_ref().map(|t| self.txt(t)).filter(|s| !s.is_empty());
                let mut cur_y = if fit.below.is_some() {
                    y + ((text_h - total as f32 * LINE_H + 2.0) / 2.0).floor()
                } else if total == 1 {
                    ty
                } else if total == 2 {
                    y + ((h - 18.0) / 2.0).floor()
                } else {
                    y + 2.0
                };
                for line in &tlines {
                    self.text(line, tx, cur_y, INK, false);
                    cur_y += LINE_H;
                }
                for line in &slines {
                    self.text(line, tx, cur_y, colour(*tone), false);
                    cur_y += LINE_H;
                }
                if let Some(rt) = row_tip {
                    self.info([x, y, (right - x).max(0.0), text_h], format!("{cap}\n{rt}"));
                }
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
            Row::Hint { text, tip } => {
                let s = self.txt(text);
                let lines = self.wrap(&s, w - 4.0);
                self.draw_lines(&lines, x + 2.0, y, h, INK);
                let max_line_w = lines.iter().map(|l| self.w(l)).fold(0.0f32, f32::max);
                let tip = self.wrap(&self.txt(tip), HINT_W).join("\n");
                self.info([x, y, max_line_w + 4.0, h], format!("{s}\n{tip}"));
            }
            Row::Trade { icon, title, colony, trader, price, price_tone, qty, accepted, enabled, tip } => {
                // A narrow row keeps the goods on its first line and the buttons on the second.
                let narrow = w < LIST[2];
                let (ty, icon_y) = if narrow { (y + 5.0, y + 1.0) } else { (ty, y + ((h - 16.0) / 2.0).floor()) };
                if !icon.is_empty() {
                    self.cmds.push(Cmd::Item { item: icon.clone(), at: [x + 2.0, icon_y], size: 16.0 });
                }
                let ink = if *accepted { INK } else { OFF };
                let name = self.capital(title);
                let (name_w, colony_right, price_x, info_w, info_h) = if narrow { (w - 127.0, x + w - 76.0, x + w - 74.0, w, 18.0) } else { (104.0, x + 154.0, x + 156.0, 200.0, h) };
                let cut_name = self.table_cell(&name, x + 21.0, ty, name_w, ink);
                let col_s = if *colony > 0 { colony.to_string() } else { "-".to_owned() };
                self.right(&col_s, colony_right, ty, if *accepted && *colony > 0 { INK } else { OFF });
                let price_s = self.txt(price);
                let p_col = if *accepted { colour(*price_tone) } else { OFF };
                self.center(&price_s, price_x, 44.0, ty, p_col, false);
                let row_tip = tip.as_ref().map(|t| self.txt(t)).filter(|s| !s.is_empty());
                if let Some(rt) = row_tip {
                    self.info([x, y, info_w, info_h], format!("{name}\n{rt}"));
                } else if cut_name {
                    self.info([x, y, info_w, info_h], name);
                }
                let by = if narrow { y + 19.0 } else { y + ((h - 14.0) / 2.0).floor() };
                let bh = 14.0;
                let single = *colony <= 1 && *trader <= 1;
                let can_sell = *accepted && *enabled && *colony > 0 && *qty > -(*colony as i32);
                let can_buy = *accepted && *enabled && *trader > 0 && *qty < (*trader as i32);
                let step_btn = |c: &mut Self, bx: f32, bw: f32, label: &str, op: u16, on: bool| {
                    let id = c.id(Act::TradeStep, (index.1 as u16) * 8 + op);
                    let rect = [bx, by, bw, bh];
                    let bg = if !on { 0x18000000 } else if c.hovered(rect) { 0x48FFD36B } else { 0x28000000 };
                    c.fill(rect, bg);
                    c.center(label, bx, bw, by + 3.0, if on { INK } else { OFF }, false);
                    let btip = if on { None } else if !*accepted { Some(c.key("ui.foundry_settlements.trade_not_accepted")) } else { None };
                    c.hit(rect, Target::Send(id), on, btip);
                };
                let qty_s = self.txt(&Txt::signed(&if *qty > 0 { format!("+{qty}") } else { qty.to_string() }));
                let q_col = if *qty > 0 { GOOD } else if *qty < 0 { 0xFF8B4513 } else { MUTED };
                // The quantity's cell grows with its digits, and the buttons make room.
                let (cell, span, offset) = if single { (26.0, 56.0, 220.0) } else { (24.0, 94.0, 202.0) };
                let qty_w = (self.w(&qty_s) + 4.0).ceil().max(cell);
                let grown = qty_w - cell;
                let trd_s = if *trader > 0 { trader.to_string() } else { "-".to_owned() };
                // A wide row's buttons shift left rather than run into the trader's count.
                let bx = if narrow { x + ((w - span - grown) / 2.0).floor() } else { (x + offset - (grown / 2.0).floor()).min(x + w - 3.0 - self.w(&trd_s) - span - grown) };
                let qty_y = by + 3.0;
                if single {
                    step_btn(self, bx, 14.0, "-", 2, can_sell);
                    self.center(&qty_s, bx + 15.0, qty_w, qty_y, q_col, false);
                    step_btn(self, bx + 16.0 + qty_w, 14.0, "+", 3, can_buy);
                } else {
                    step_btn(self, bx, 12.0, "<<", 0, can_sell);
                    step_btn(self, bx + 13.0, 10.0, "<", 1, can_sell);
                    step_btn(self, bx + 24.0, 10.0, "-", 2, can_sell);
                    self.center(&qty_s, bx + 35.0, qty_w, qty_y, q_col, false);
                    step_btn(self, bx + 36.0 + qty_w, 10.0, "+", 3, can_buy);
                    step_btn(self, bx + 47.0 + qty_w, 10.0, ">", 4, can_buy);
                    step_btn(self, bx + 58.0 + qty_w, 12.0, ">>", 5, can_buy);
                }
                self.right(&trd_s, x + w - 2.0, ty, if *trader > 0 { INK } else { OFF });
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
            Row::Build { icon, title, cost, lock, tip, act } => {
                if !icon.is_empty() {
                    self.cmds.push(Cmd::Item { item: icon.clone(), at: [x + 2.0, y + ((h - 16.0) / 2.0).floor()], size: 16.0 });
                }
                let (t, c_s) = (self.txt(title), self.txt(cost));
                let lock_s = lock.as_ref().map(|l| self.txt(l));
                let extra_tip = tip.as_ref().map(|l| self.txt(l)).filter(|s| !s.is_empty());
                let hover_tip = if let Some(ref l) = lock_s {
                    Some(match extra_tip {
                        Some(ref e) => format!("{t}\n{e}\n{l}"),
                        None => format!("{t}\n{l}"),
                    })
                } else {
                    extra_tip.map(|e| format!("{t}\n{e}"))
                };
                if lock_s.is_some() {
                    self.hit(r, Target::Info, false, hover_tip);
                } else {
                    self.row_hover(r, index, *act, hover_tip);
                }
                let tx = x + 22.0;
                let max_w = w - 26.0;
                let title_col = if lock_s.is_some() { OFF } else { INK };
                if w < LIST[2] {
                    let mut lines: Vec<(String, u32)> = self.wrap(&t, max_w).into_iter().map(|l| (l, title_col)).collect();
                    lines.extend(self.wrap(&c_s, max_w).into_iter().map(|l| (l, MUTED)));
                    lines.extend(lock_s.iter().flat_map(|l| self.wrap(l, max_w)).map(|l| (l, BAD)));
                    let top = y + ((h - (lines.len() as f32 * 9.0 - 1.0)) / 2.0).floor();
                    for (i, (line, argb)) in lines.iter().enumerate() {
                        self.text(line, tx, top + i as f32 * 9.0, *argb, false);
                    }
                } else if let Some(l) = lock_s {
                    self.fit(&t, tx, y + 2.0, max_w, title_col);
                    self.fit(&c_s, tx, y + 11.0, max_w, MUTED);
                    self.fit(&l, tx, y + 20.0, max_w, BAD);
                } else {
                    let top = y + ((h - 18.0) / 2.0).floor();
                    self.fit(&t, tx, top, max_w, title_col);
                    self.fit(&c_s, tx, top + 10.0, max_w, MUTED);
                }
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
            Row::PlacedOrder { title, sub, priority, can_cancel, manage, tip } => {
                let (t, s) = (self.txt(title), self.txt(sub));
                let cancel_w = self.cancel_w();
                let text_w = self.placed_order_text_w(w);
                let (tlines, slines) = (self.wrap(&t, text_w), self.wrap(&s, text_w));
                let mut cur_y = if tlines.len() + slines.len() <= 2 { y + ((h - 18.0) / 2.0).floor() } else { y + 2.0 };
                for (line, argb) in tlines.iter().map(|l| (l, INK)).chain(slines.iter().map(|l| (l, MUTED))) {
                    self.text(line, x + 2.0, cur_y, argb, false);
                    cur_y += LINE_H;
                }
                if let Some(rt) = tip.as_ref().map(|x| self.txt(x)).filter(|x| !x.is_empty()) {
                    self.info([x, y, text_w + 4.0, h], format!("{t}\n{rt}"));
                }
                let by = y + ((h - 14.0) / 2.0).floor();
                let bh = 14.0;
                let mini_btn = |c: &mut Self, bx: f32, bw: f32, label: &str, id: crate::core::ui::ids::Id, on: bool, btip: Option<String>| {
                    let rect = [bx, by, bw, bh];
                    let bg = if !on { 0x18000000 } else if c.hovered(rect) { 0x48FFD36B } else { 0x28000000 };
                    c.fill(rect, bg);
                    c.center(label, bx, bw, by + 3.0, if on { INK } else { OFF }, false);
                    c.hit(rect, Target::Send(id), on, btip);
                };
                let down_id = self.id(Act::OrderStep, (index.1 as u16) * 2);
                let up_id = self.id(Act::OrderStep, (index.1 as u16) * 2 + 1);
                let cancel_id = self.id(Act::OrderCancel, index.1 as u16);
                let bx = x + w - cancel_w - 56.0;
                mini_btn(self, bx, 14.0, "-", down_id, *manage && *priority > -9, None);
                self.center(&priority.to_string(), bx + 14.0, 22.0, by + 3.0, INK, false);
                mini_btn(self, bx + 36.0, 14.0, "+", up_id, *manage && *priority < 99, None);
                let cancel_label = self.key("ui.foundry_settlements.build_cancel");
                let cancel_tip = (!*can_cancel).then(|| self.key("ui.foundry_settlements.build_repair_no_cancel"));
                mini_btn(self, bx + 54.0, cancel_w, &cancel_label, cancel_id, *manage && *can_cancel, cancel_tip);
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
        }
    }
}

/// A goods row's controls: the buttons' widths, the text's width, and the lines below when they don't fit beside.
struct GoodsFit {
    widths: Vec<f32>,
    text_w: f32,
    below: Option<Below>,
}

struct Below {
    /// (line, x from the row's left) of each button, then of the value when it isn't beside the text.
    spots: Vec<(usize, f32)>,
}

fn goods_text_h(lines: usize) -> f32 {
    (lines as f32 * LINE_H + 4.0).max(18.0)
}

/// Whether a fitted part's note has too little room beside the health bar.
fn part_note_below(w: f32) -> bool {
    w - 212.0 < 60.0
}

fn part_note_w(w: f32) -> f32 {
    if part_note_below(w) { w - 128.0 } else { w - 212.0 }
}

#[cfg(test)]
mod capital_tests {
    use super::*;

    #[test]
    fn capital_dots_the_i_only_for_turkic_viewers() {
        assert_eq!(capital("iş", true), "İş");
        assert_eq!(capital("ılık", true), "Ilık");
        assert_eq!(capital("İş", true), "İş");
        assert_eq!(capital("iron", false), "Iron");
        assert_eq!(capital("äpfel", false), "Äpfel");
    }

    #[test]
    fn capital_keeps_std_uppercasing_for_other_first_chars() {
        for turkic in [false, true] {
            assert_eq!(capital("", turkic), "");
            assert_eq!(capital("ğ", turkic), "Ğ");
            assert_eq!(capital("مرحبا", turkic), "مرحبا");
            // std uppercases the sharp s to two letters.
            assert_eq!(capital("ß", turkic), "SS");
        }
    }

    #[test]
    fn capital_of_a_composed_row_follows_the_viewers_language_code() {
        let p = PaperView {
            offer_base: 0,
            tab: 0,
            title: Txt::lit("t"),
            sub: Txt::lit(""),
            row_h: 14,
            rows: vec![
                Row::Pair { left: Txt::key("row"), right: Txt::lit(""), tone: Tone::Ink },
                Row::Pair { left: Txt::lit("iron ingot"), right: Txt::lit(""), tone: Tone::Ink },
                Row::Pair { left: Txt::item("mymod:iron_gear"), right: Txt::lit(""), tone: Tone::Ink },
            ],
            back: false,
        };
        let view = View { title: Txt::lit("t"), scroll: 0, manage: false, edit_perms: false, hidden_tabs: 0, extra_tabs: Vec::new(), body: crate::core::ui::view::Body::Hut(p.clone()) };
        // Real `language.code` values from the pinned 26.3 vanilla assets (assets/minecraft/lang/<file>.json):
        // tr_tr = tur_TR, az_az = aze_AZ, en_us = en_us, de_de = deu_DE, ar_sa = ara_SA.
        for (code, word, shown) in [("tur_TR", "iş", "İş"), ("aze_AZ", "iş", "İş"), ("en_us", "iron", "Iron"), ("deu_DE", "iron", "Iron"), ("ara_SA", "iron", "Iron")] {
            let tr = |key: &str| match key {
                "language.code" => Some(code.to_owned()),
                "row" => Some(word.to_owned()),
                _ => None,
            };
            let env = Env { measure: &|s| s.chars().count() as f32 * 6.0, tr: &tr, pointer: [-1.0, -1.0], pressed: None };
            let frame = compose(&view, &p, 0, Page::FULL, &env);
            let drawn = |want: &str| frame.cmds.iter().any(|c| matches!(c, Cmd::Text { text, .. } if text == want));
            assert!(drawn(shown) && drawn("Iron ingot") && drawn("Iron gear"), "{code}: {:?}", frame.cmds);
        }
    }
}
