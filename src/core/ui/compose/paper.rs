//! Drawing the paper windows (hut window, body sheet, colony sheets): MineColonies' wide parchment page
//! (`builder_paper_wide2`, as its hire window uses), the module tabs on its left, the sketched header
//! strip, a scrolling list of rows and the Back/Close buttons. Same contract as the town hall's
//! compose: draw commands and hit rectangles, no engine types.

use super::{C, Cmd, Env, Frame, ListInfo, Target};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BAD, BUTTON_H, GOOD, INK, MUTED, OFF, TITLE, strip_step};
use crate::core::ui::list::{ListGeom, Rect, ellipsize, inside};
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

/// The list a paper window scrolls.
pub fn geom(p: &PaperView) -> ListGeom {
    ListGeom { rect: LIST, row_h: f32::from(p.row_h), rows: p.rows.len() }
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
    let geom = geom(p);
    let scroll = geom.clamp(scroll as i64);
    let window = view.body.strip();
    // The colony sheets have their own action ids, so a press made on one can't land on a hut or a body sheet.
    let (tab_act, row_act) = if window == Some(Window::Colony) { (Act::SheetTab, Act::SheetRow) } else { (Act::PaperTab, Act::PaperRow) };
    let mut c = C { env, cmds: Vec::new(), hits: Vec::new(), scroll: scroll as u16, bx: PX };
    c.paper_page(window, view.hidden_tabs, p.tab, tab_act, &p.title);
    let sub = c.txt(&p.sub);
    c.center(&sub, PX + 30.0, 346.0, 32.0, MUTED, false);
    for row in geom.window(scroll) {
        if let Some(r) = geom.row_rect(row, scroll) {
            c.paper_row(&p.rows[row], (row_act, row), r, row % 2 == 1);
        }
    }
    c.paper_footer(p.back);
    let list: Option<ListInfo> = c.scrollbar(geom, scroll);
    if let Some(tip) = c.hits.iter().rev().find(|h| inside(h.rect, env.pointer)).and_then(|h| h.tip.clone()) {
        c.cmds.push(Cmd::Tooltip(tip.split('\n').map(str::to_owned).collect()));
    }
    Frame { size: SIZE, cmds: c.cmds, hits: c.hits, list, scroll, pan: None }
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

    /// Text cut to `max_w`; when it was cut, the row `r` shows it in full under the pointer.
    fn whole(&mut self, s: &str, x: f32, y: f32, max_w: f32, argb: u32, r: Rect) {
        if self.fit(s, x, y, max_w, argb) != s {
            self.info(r, s.to_owned());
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
                self.whole(&s, x, ty, w, TITLE, r);
                self.fill([x, y + h - 2.0, w, 1.0], 0x40000000);
            }
            Row::Text { text, tone } => {
                let s = self.txt(text);
                self.whole(&s, x + 2.0, ty, w - 4.0, colour(*tone), r);
            }
            Row::Pair { left, right, tone } => {
                let (l, rt) = (self.txt(left), self.txt(right));
                let rw = self.w(&rt).min(w * 0.5);
                self.whole(&capital(&l), x + 2.0, ty, w - rw - 12.0, INK, r);
                let rt = ellipsize(&rt, rw, self.env.measure);
                self.right(&rt, x + w - 2.0, ty, colour(*tone));
            }
            Row::Meter { label, value, pct, tone } => {
                let s = self.txt(label);
                self.fit(&s, x + 2.0, ty, 100.0, INK);
                let c = match tone {
                    Tone::Bad => BAD,
                    Tone::Good => GOOD,
                    _ => 0xFF3A6EA5,
                };
                self.bar([x + 106.0, y + ((h - 9.0) / 2.0).floor(), 120.0, 9.0], f32::from(*pct) / 100.0, c);
                let v = self.txt(value);
                let cut = ellipsize(&v, w - 232.0, self.env.measure);
                if cut != v {
                    self.info(r, v);
                }
                self.right(&cut, x + w - 2.0, ty, colour(*tone));
            }
            Row::Part { label, depth, pct, state, note, act } => {
                let tip = Some(self.key("ui.foundry_settlements.body_part_tip"));
                self.row_hover(r, index, *act, tip);
                let indent = f32::from((*depth).min(4)) * 9.0;
                let s = capital(&self.txt(label));
                let ink = if matches!(state, PartState::Missing) { OFF } else { INK };
                self.fit(&s, x + 2.0 + indent, ty, 120.0 - indent, ink);
                if !matches!(state, PartState::Missing) {
                    let tone = if *pct <= 33 { BAD } else if *pct <= 66 { 0xFFB8860B } else { GOOD };
                    self.bar([x + 126.0, y + ((h - 7.0) / 2.0).floor(), 50.0, 7.0], f32::from(*pct) / 100.0, tone);
                    self.text(&format!("{pct}%"), x + 180.0, ty, INK, false);
                }
                match state {
                    PartState::Missing => {
                        let s = self.key("ui.foundry_settlements.body_part_missing");
                        self.text(&s, x + 126.0, ty, BAD, false);
                    }
                    PartState::Fitted => {
                        let item = note.as_ref().map(|n| self.txt(n)).unwrap_or_default();
                        let s = Txt::Key { key: "ui.foundry_settlements.body_part_fitted".into(), args: vec![Txt::lit(item)] };
                        let s = self.txt(&s);
                        self.fit(&s, x + 210.0, ty, w - 212.0, 0xFF3A6EA5);
                    }
                    PartState::Natural => {}
                }
            }
            Row::Item { title, sub, tone, act } => {
                let (t, s) = (self.txt(title), self.txt(sub));
                // The second line is where the reason is: all of it under the pointer when it is cut.
                let cut = ellipsize(&s, w - 4.0, self.env.measure) != s;
                self.row_hover(r, index, *act, cut.then(|| s.clone()));
                self.fit(&t, x + 2.0, y + 3.0, w - 4.0, INK);
                self.fit(&s, x + 2.0, y + 13.0, w - 4.0, colour(*tone));
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
            Row::Button { lead, label, tip, enabled, marked } => {
                let by = y + ((h - BUTTON_H) / 2.0).floor();
                let label = self.txt(label);
                let tip = tip.as_ref().map(|t| self.txt(t));
                let target = Target::Send(self.id(index.0, index.1 as u16));
                match lead {
                    Some(lead) => {
                        let s = self.txt(lead);
                        self.whole(&s, x + 2.0, ty, w - SMALL - 12.0, INK, [x, y, w - SMALL - 4.0, h]);
                        self.small_button([x + w - SMALL, by, SMALL, BUTTON_H], &label, *enabled, target, tip, *marked);
                    }
                    None => self.small_button([x, by, WIDE, BUTTON_H], &label, *enabled, target, tip, *marked),
                }
            }
            Row::Skill { name, level, prio, xp, act } => {
                let tip = Some(self.key("ui.foundry_settlements.body_skill_tip"));
                self.row_hover(r, index, *act, tip);
                let s = self.txt(name);
                self.fit(&s, x + 2.0, ty, 130.0, INK);
                let lv = Txt::Key { key: "ui.foundry_settlements.body_skill_level".into(), args: vec![Txt::lit(level.to_string())] };
                let lv = self.txt(&lv);
                self.text(&lv, x + 140.0, ty, INK, false);
                self.text(&format!("{xp} xp"), x + 190.0, ty, MUTED, false);
                let label = if *prio == 0 {
                    self.key("screen.foundry_settlements.priority_off")
                } else {
                    Txt::Key { key: "ui.foundry_settlements.body_prio".into(), args: vec![Txt::lit(prio.to_string())] }.render(self.env.tr)
                };
                let box_ = [x + w - 84.0, y + 1.0, 84.0, h - 2.0];
                self.fill(box_, if *prio == 0 { 0x20000000 } else { 0x40FFD36B });
                self.center(&label, box_[0], box_[2], ty, if *prio == 0 { OFF } else { INK }, false);
            }
            Row::Goods { icon, title, sub, value, tone, buttons } => {
                if !icon.is_empty() {
                    self.cmds.push(Cmd::Item { item: icon.clone(), at: [x + 2.0, y + ((h - 16.0) / 2.0).floor()], size: 16.0 });
                }
                // The buttons from the right edge, the first one rightmost.
                let by = y + ((h - BUTTON_H) / 2.0).floor();
                let mut right = x + w;
                for (i, b) in buttons.iter().enumerate() {
                    let bw = GOODS_BUTTON[i.min(1)];
                    right -= bw;
                    let label = self.txt(&b.label);
                    let tip = b.tip.as_ref().map(|t| self.txt(t));
                    let id = self.id(index.0, index.1 as u16).with_right(b.right);
                    self.small_button([right, by, bw, BUTTON_H], &label, b.enabled, Target::Send(id), tip, b.marked);
                    right -= 2.0;
                }
                let value = self.txt(value);
                let vw = self.w(&value).min(90.0);
                if !value.is_empty() {
                    let cut = ellipsize(&value, vw, self.env.measure);
                    self.right(&cut, right - 4.0, ty, INK);
                    right -= vw + 8.0;
                }
                let tx = x + 22.0;
                let max_w = right - 4.0 - tx;
                let (t, s) = (self.txt(title), self.txt(sub));
                let text_area = [x, y, right - x, h];
                if s.is_empty() {
                    self.whole(&capital(&t), tx, ty, max_w, INK, text_area);
                } else {
                    let top = y + ((h - 18.0) / 2.0).floor();
                    let cut_t = self.fit(&capital(&t), tx, top, max_w, INK) != capital(&t);
                    let cut_s = self.fit(&s, tx, top + 10.0, max_w, colour(*tone)) != s;
                    // Either line cut: both in full under the pointer.
                    if cut_t || cut_s {
                        self.info(text_area, format!("{}\n{s}", capital(&t)));
                    }
                }
                self.fill([x, y + h - 1.0, w, 1.0], 0x20000000);
            }
            Row::Hint { text, tip } => {
                let s = self.txt(text);
                let shown = self.fit(&s, x + 2.0, ty, w - 4.0, INK);
                let tip = self.wrap(&self.txt(tip), HINT_W).join("\n");
                self.info([x, y, self.w(&shown) + 4.0, h], format!("{s}\n{tip}"));
            }
        }
    }
}
