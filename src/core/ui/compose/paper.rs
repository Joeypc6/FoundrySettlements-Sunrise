//! Drawing the paper windows (hut window, body sheet, colony sheets): MineColonies' wide parchment page
//! (`builder_paper_wide2`, as its hire window uses), the module tabs on its left, the sketched header
//! strip, a scrolling list of rows and the Back/Close buttons. Same contract as the town hall's
//! compose: draw commands and hit rectangles, no engine types.

use super::{C, Cmd, Env, Frame, ListInfo, StockFilter, StockSort, Target};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BAD, BUTTON_H, GOOD, INK, MUTED, OFF, TITLE, strip_step};
use crate::core::ui::list::{ListGeom, Rect, inside};
use crate::core::ui::paper::{PartState, PaperView, Row, Tone};
use crate::core::ui::registry::{self, Window};
use crate::core::ui::view::{Txt, View};

/// The window: the tabs (32 wide, overlapping the paper by 12) and the 400 x 244 page.
pub const SIZE: [f32; 2] = [420.0, 244.0];
/// The page's left edge.
pub const PX: f32 = 20.0;
pub const PAGE_W: f32 = 400.0;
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

/// The list a paper window scrolls.
pub fn geom(p: &PaperView) -> ListGeom {
    ListGeom::fixed(LIST, f32::from(p.row_h), p.rows.len())
}

/// The list the Stock tab scrolls (below its search & sort toolbar).
pub fn stock_geom(p: &PaperView) -> ListGeom {
    ListGeom::fixed(STOCK_LIST, f32::from(p.row_h), p.rows.len())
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

/// A list entry starts with a capital (the part and material names are written to stand mid-sentence).
fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

pub fn compose(view: &View, p: &PaperView, scroll: usize, env: &Env) -> Frame {
    let window = view.body.strip();
    // The colony sheets have their own action ids, so a press made on one can't land on a hut or a body sheet.
    let (tab_act, row_act) = if window == Some(Window::Colony) { (Act::SheetTab, Act::SheetRow) } else { (Act::PaperTab, Act::PaperRow) };
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), scroll: 0 };
    let base_h = f32::from(p.row_h);
    let heights: Vec<f32> = p.rows.iter().map(|row| c.paper_row_height(row, LIST[2], base_h)).collect();
    let geom = ListGeom::variable(LIST, base_h, heights);
    let scroll = geom.clamp(scroll as i64);
    c.scroll = scroll as u16;
    c.paper_page(window, view.hidden_tabs, p.tab, tab_act, &p.title);
    let sub = c.txt(&p.sub);
    c.center(&sub, PX + 30.0, 346.0, 32.0, MUTED, false);
    for row in geom.window(scroll) {
        if let Some(r) = geom.row_rect(row, scroll) {
            let first_hit = c.hits.len();
            c.paper_row(&p.rows[row], (row_act, row), r, row % 2 == 1);
            if p.offer_base != 0 {
                let offer = p.offer_base + row as u32;
                for hit in &mut c.hits[first_hit..] {
                    if matches!(hit.target, Target::Send(id) if id.act == Act::PaperRow) {
                        hit.target = Target::Send(crate::core::ui::ids::Id::new(Act::CargoOffer, (offer & 0xfff) as u16).with_scroll((offer >> 12) as u16));
                    }
                }
            }
        }
    }
    c.paper_footer(p.back);
    let list: Option<ListInfo> = c.scrollbar(geom, scroll);
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        c.cmds.push(Cmd::Tooltip(tip.split('\n').map(str::to_owned).collect()));
    }
    Frame { size: SIZE, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}

pub fn compose_stock(view: &View, p: &PaperView, scroll: usize, filter: StockFilter<'_>, env: &Env) -> Frame {
    let query = filter.query.trim().to_ascii_lowercase();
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
                let name = title.render(env.tr);
                if !query.is_empty() {
                    let sub_s = sub.render(env.tr);
                    let matches = name.to_ascii_lowercase().contains(&query)
                        || icon.to_ascii_lowercase().contains(&query)
                        || sub_s.to_ascii_lowercase().contains(&query);
                    if !matches {
                        continue;
                    }
                }
                section_goods.push((name.to_ascii_lowercase(), row.clone()));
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
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), cuts: Vec::new(), scroll: 0 };
    let base_h = f32::from(p.row_h);
    let heights: Vec<f32> = visible.iter().map(|row| c.paper_row_height(row, STOCK_LIST[2], base_h)).collect();
    let geom = ListGeom::variable(STOCK_LIST, base_h, heights);
    let scroll = geom.clamp(scroll as i64);
    c.scroll = scroll as u16;
    c.paper_page(window, view.hidden_tabs, p.tab, Act::SheetTab, &p.title);
    let sub = c.txt(&p.sub);
    c.center(&sub, PX + 30.0, 346.0, 32.0, MUTED, false);

    // Paper-style search box and sort toggle above the list.
    let sort_label = match filter.sort {
        StockSort::Count => c.key("ui.foundry_settlements.stock_sort_count"),
        StockSort::Name => c.key("ui.foundry_settlements.stock_sort_name"),
    };
    let sort_w = (c.w(&sort_label) + 10.0).ceil().max(104.0).min(180.0);
    let search_w = (STOCK_LIST[2] - sort_w - 4.0).max(80.0);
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
            c.paper_row(&visible[row], (Act::SheetRow, row), r, row % 2 == 1);
        }
    }
    c.paper_footer(p.back);
    let list: Option<ListInfo> = c.scrollbar(geom, scroll);
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        c.cmds.push(Cmd::Tooltip(tip.split('\n').map(str::to_owned).collect()));
    }
    Frame { size: SIZE, cmds: c.cmds, hits: c.hits, list, scroll, pan: None, cuts: c.cuts }
}

impl C<'_> {
    /// The page, its side tabs and the sketched header strip with the title.
    pub(super) fn paper_page(&mut self, window: Option<Window>, hidden: u32, tab: u8, tab_act: Act, title: &Txt) {
        self.sprite("builder_paper_wide2", [PX, 0.0, PAGE_W, 244.0]);
        if let Some(window) = window {
            self.paper_tabs(window, hidden, tab, tab_act);
        }
        self.sprite("builder_sketch_left", [PX + 24.0, 12.0, 6.0, 15.0]);
        self.sprite("builder_sketch_center", [PX + 30.0, 12.0, 346.0, 15.0]);
        self.sprite("builder_sketch_right", [PX + 376.0, 12.0, 6.0, 15.0]);
        let title = self.txt(title);
        self.center(&title, PX + 30.0, 346.0, 16.0, TITLE, false);
    }

    pub(super) fn paper_footer(&mut self, back: bool) {
        if back {
            let label = self.key("screen.foundry_settlements.back");
            let target = Target::Send(self.id(Act::Back, 0));
            self.small_button([PX + 24.0, 216.0, SMALL, BUTTON_H], &label, true, target, None, false);
        }
        let label = self.key("screen.foundry_settlements.close");
        let target = Target::Send(self.id(Act::Close, 0));
        self.small_button([PX + PAGE_W - 24.0 - SMALL, 216.0, SMALL, BUTTON_H], &label, true, target, None, false);
    }

    fn paper_tabs(&mut self, window: Window, hidden: u32, current: u8, act: Act) {
        let step = strip_step(registry::tabs(window).len(), TAB_STEP, TAB_Y, TAB[1], SIZE[1]);
        let h = step.min(TAB[1]);
        let icon_s = (h - 6.0).min(20.0);
        for (i, (slot, tab)) in registry::shown(window, hidden).enumerate() {
            let y = TAB_Y + step * i as f32;
            // The page's tab sticks out of the page; the open one is drawn pushed in.
            let x = if current == slot { 6.0 } else { 0.0 };
            self.sprite(SIDE_TEXTURES[i % SIDE_TEXTURES.len()], [x, y, TAB[0], h]);
            self.sprite(tab.icon, [x + 5.0 + (20.0 - icon_s) / 2.0, y + (h - icon_s) / 2.0, icon_s, icon_s]);
            let rect = [0.0, y, TAB[0] + 6.0, h];
            if current != slot && self.hovered(rect) {
                self.fill([x, y, TAB[0], h], 0x30FFFFFF);
            }
            let tip = Some(self.key(tab.title));
            let target = Target::Send(self.id(act, u16::from(slot)));
            self.hit(rect, target, true, tip);
        }
    }

    /// A button that keeps its own reason as the tooltip when it is disabled (the town hall's
    /// buttons only say "no rights").
    pub(super) fn small_button(&mut self, rect: Rect, label: &str, enabled: bool, target: Target, tip: Option<String>, marked: bool) {
        let tip = if enabled { tip } else { Some(tip.unwrap_or_else(|| self.key("ui.foundry_settlements.no_rights"))) };
        self.button(rect, label, enabled, target, tip.clone(), marked);
        // `button` replaces a disabled one's tooltip: put the reason back.
        if let Some(h) = self.hits.last_mut() {
            h.tip = tip;
        }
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

    fn paper_row_height(&self, row: &Row, w: f32, base_h: f32) -> f32 {
        match row {
            Row::Header(t) => Self::lines_h(self.wrap(&self.txt(t), w).len(), base_h),
            Row::Text { text, .. } => Self::lines_h(self.wrap(&self.txt(text), w - 4.0).len(), base_h),
            Row::Pair { left, right, .. } => {
                let (l, rt) = (capital(&self.txt(left)), self.txt(right));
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
                let llines = self.wrap(&capital(&self.txt(label)), (120.0 - indent).max(30.0)).len();
                let nlines = if matches!(state, PartState::Fitted) {
                    let item = note.as_ref().map(|n| self.txt(n)).unwrap_or_default();
                    let s = self.txt(&Txt::Key { key: "ui.foundry_settlements.body_part_fitted".into(), args: vec![Txt::lit(item)] });
                    self.wrap(&s, (w - 212.0).max(30.0)).len()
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
            Row::Skill { name, .. } => {
                let nlines = self.wrap(&self.txt(name), 130.0).len();
                Self::lines_h(nlines, base_h)
            }
            Row::Goods { title, sub, value, buttons, .. } => {
                let mut right = w;
                for (i, b) in buttons.iter().enumerate() {
                    let bw = (self.w(&self.txt(&b.label)) + 10.0).ceil().max(GOODS_BUTTON[i.min(1)]);
                    right -= bw + 2.0;
                }
                let value = self.txt(value);
                if !value.is_empty() {
                    right -= self.w(&value) + 8.0;
                }
                let max_w = (right - 26.0).max(40.0);
                let (cap, s) = (capital(&self.txt(title)), self.txt(sub));
                let tlines = self.wrap(&cap, max_w).len().max(1);
                let slines = if s.is_empty() { 0 } else { self.wrap(&s, max_w).len().max(1) };
                if tlines + slines <= 2 { base_h } else { base_h.max((tlines + slines) as f32 * LINE_H + 4.0) }
            }
            Row::Hint { text, .. } => Self::lines_h(self.wrap(&self.txt(text), w - 4.0).len(), base_h),
            Row::Trade { .. } | Row::Build { .. } | Row::PlacedOrder { .. } => base_h,
        }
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
                let (l, rt) = (capital(&self.txt(left)), self.txt(right));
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
                let s = capital(&self.txt(label));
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
                        for (i, line) in self.wrap(&s, (w - 212.0).max(30.0)).iter().enumerate() {
                            self.text(line, x + 210.0, first_y + i as f32 * LINE_H, 0xFF3A6EA5, false);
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
            Row::Skill { name, level, prio, xp, act } => {
                let tip = Some(self.key("ui.foundry_settlements.body_skill_tip"));
                self.row_hover(r, index, *act, tip);
                let s = self.txt(name);
                let nlines = self.wrap(&s, 130.0);
                self.draw_lines(&nlines, x + 2.0, y, h, INK);
                let lv = Txt::Key { key: "ui.foundry_settlements.body_skill_level".into(), args: vec![Txt::lit(level.to_string())] };
                let lv = self.txt(&lv);
                self.text(&lv, x + 140.0, ty, INK, false);
                self.text(&format!("{xp} xp"), x + 190.0, ty, MUTED, false);
                let label = if *prio == 0 {
                    self.key("screen.foundry_settlements.priority_off")
                } else {
                    Txt::Key { key: "ui.foundry_settlements.body_prio".into(), args: vec![Txt::lit(prio.to_string())] }.render(self.env.tr)
                };
                let box_w = (self.w(&label) + 8.0).ceil().max(84.0);
                let box_ = [x + w - box_w, y + 1.0, box_w, h - 2.0];
                self.fill(box_, if *prio == 0 { 0x20000000 } else { 0x40FFD36B });
                self.center(&label, box_[0], box_[2], ty, if *prio == 0 { OFF } else { INK }, false);
            }
            Row::Goods { icon, title, sub, value, tone, buttons, tip } => {
                if !icon.is_empty() {
                    self.cmds.push(Cmd::Item { item: icon.clone(), at: [x + 2.0, y + ((h - 16.0) / 2.0).floor()], size: 16.0 });
                }
                // The buttons from the right edge, the first one rightmost.
                let by = y + ((h - BUTTON_H) / 2.0).floor();
                let mut right = x + w;
                for (i, b) in buttons.iter().enumerate() {
                    let label = self.txt(&b.label);
                    let bw = (self.w(&label) + 10.0).ceil().max(GOODS_BUTTON[i.min(1)]);
                    right -= bw;
                    let tip = b.tip.as_ref().map(|t| self.txt(t));
                    let id = self.id(index.0, index.1 as u16).with_right(b.right);
                    self.small_button([right, by, bw, BUTTON_H], &label, b.enabled, Target::Send(id), tip, b.marked);
                    right -= 2.0;
                }
                let value = self.txt(value);
                if !value.is_empty() {
                    let vw = self.w(&value);
                    self.right(&value, right - 4.0, ty, INK);
                    right -= vw + 8.0;
                }
                let tx = x + 22.0;
                let max_w = (right - 4.0 - tx).max(40.0);
                let (t, s) = (self.txt(title), self.txt(sub));
                let cap = capital(&t);
                let text_area = [x, y, (right - x).max(0.0), h];
                let row_tip = tip.as_ref().map(|t| self.txt(t)).filter(|s| !s.is_empty());
                let tlines = self.wrap(&cap, max_w);
                let slines = if s.is_empty() { Vec::new() } else { self.wrap(&s, max_w) };
                let total = tlines.len().max(1) + slines.len();
                let mut cur_y = if total == 1 {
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
                    self.info(text_area, format!("{cap}\n{rt}"));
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
                if !icon.is_empty() {
                    self.cmds.push(Cmd::Item { item: icon.clone(), at: [x + 2.0, y + ((h - 16.0) / 2.0).floor()], size: 16.0 });
                }
                let ink = if *accepted { INK } else { OFF };
                let name = capital(&self.txt(title));
                let cut_name = self.table_cell(&name, x + 21.0, ty, 104.0, ink);
                let col_s = if *colony > 0 { colony.to_string() } else { "-".to_owned() };
                self.right(&col_s, x + 154.0, ty, if *accepted && *colony > 0 { INK } else { OFF });
                let price_s = self.txt(price);
                let p_col = if *accepted { colour(*price_tone) } else { OFF };
                self.center(&price_s, x + 156.0, 44.0, ty, p_col, false);
                let row_tip = tip.as_ref().map(|t| self.txt(t)).filter(|s| !s.is_empty());
                if let Some(rt) = row_tip {
                    self.info([x, y, 200.0, h], format!("{name}\n{rt}"));
                } else if cut_name {
                    self.info([x, y, 200.0, h], name);
                }
                let by = y + ((h - 14.0) / 2.0).floor();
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
                let cx = x + 202.0;
                if single {
                    step_btn(self, cx + 18.0, 14.0, "-", 2, can_sell);
                    let qty_s = if *qty > 0 { format!("+{qty}") } else if *qty < 0 { qty.to_string() } else { "0".to_owned() };
                    let q_col = if *qty > 0 { GOOD } else if *qty < 0 { 0xFF8B4513 } else { MUTED };
                    self.center(&qty_s, cx + 33.0, 26.0, ty, q_col, false);
                    step_btn(self, cx + 60.0, 14.0, "+", 3, can_buy);
                } else {
                    step_btn(self, cx, 12.0, "<<", 0, can_sell);
                    step_btn(self, cx + 13.0, 10.0, "<", 1, can_sell);
                    step_btn(self, cx + 24.0, 10.0, "-", 2, can_sell);
                    let qty_s = if *qty > 0 { format!("+{qty}") } else if *qty < 0 { qty.to_string() } else { "0".to_owned() };
                    let q_col = if *qty > 0 { GOOD } else if *qty < 0 { 0xFF8B4513 } else { MUTED };
                    self.center(&qty_s, cx + 35.0, 24.0, ty, q_col, false);
                    step_btn(self, cx + 60.0, 10.0, "+", 3, can_buy);
                    step_btn(self, cx + 71.0, 10.0, ">", 4, can_buy);
                    step_btn(self, cx + 82.0, 12.0, ">>", 5, can_buy);
                }
                let trd_s = if *trader > 0 { trader.to_string() } else { "-".to_owned() };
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
                if let Some(l) = lock_s {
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
                let top = y + ((h - 18.0) / 2.0).floor();
                let text_w = w - 112.0;
                self.fit(&t, x + 2.0, top, text_w, INK);
                self.fit(&s, x + 2.0, top + 10.0, text_w, MUTED);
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
                let bx = x + w - 106.0;
                mini_btn(self, bx, 14.0, "-", down_id, *manage && *priority > -9, None);
                self.center(&priority.to_string(), bx + 14.0, 22.0, by + 3.0, INK, false);
                mini_btn(self, bx + 36.0, 14.0, "+", up_id, *manage && *priority < 99, None);
                let cancel_label = self.key("ui.foundry_settlements.build_cancel");
                let cancel_tip = (!*can_cancel).then(|| self.key("ui.foundry_settlements.build_repair_no_cancel"));
                mini_btn(self, bx + 54.0, 50.0, &cancel_label, cancel_id, *manage && *can_cancel, cancel_tip);
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
        }
    }
}
