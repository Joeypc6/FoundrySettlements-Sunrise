//! The overview rows of a list: cards with a figure ([`Row::Tiles`]), a setting with its options side by side
//! ([`Row::Choice`]), status badges ([`Row::Pills`]), what an empty list says ([`Row::Empty`]) and the panel
//! behind each section.

use super::paper::{LINE_H, LIST, colour};
use super::{C, Target};
use crate::core::ui::ids::Act;
use crate::core::ui::layout::{BAD, GOOD, INK, MUTED, OFF, TITLE, WHITE};
use crate::core::ui::list::{ListGeom, Rect};
use crate::core::ui::paper::{MAX_OPTIONS, Pill, RowButton, Tile, Tone};
use crate::core::ui::view::Txt;

const GOLD: u32 = 0xFFB8860B;
const WELL: u32 = 0x60FFF8E4;
const EDGE: u32 = 0x503B2F1A;
const INFO: u32 = 0xFF3A6EA5;

const TILE_GAP: f32 = 4.0;
const TILE_H: f32 = 24.0;
const TILE_BAR_H: f32 = 31.0;

pub(super) const OPTION_H: f32 = 14.0;
const OPTION_GAP: f32 = 2.0;
const OPTION_STEP: f32 = OPTION_H + OPTION_GAP;
/// The least a setting's name keeps beside its options; with less they stand below it.
const NAME_MIN: f32 = 110.0;

const PILL_H: f32 = 11.0;
const PILL_STEP: f32 = 14.0;
const PILL_GAP: f32 = 3.0;

/// The air above a section's title.
pub(super) const HEADER_GAP: f32 = 3.0;
/// How far a section's panel stands out of its rows.
const PANEL_OUT: f32 = 3.0;

/// Where a setting's texts and options go.
pub(super) struct ChoiceFit {
    left: f32,
    text_w: f32,
    title: Vec<String>,
    sub: Vec<String>,
    /// (line, x from the row's left, width) of each option; line 0 is beside the texts unless `below`.
    spots: Vec<(usize, f32, f32)>,
    below: bool,
}

impl ChoiceFit {
    fn lines(&self) -> usize {
        self.title.len() + self.sub.len()
    }

    /// The height of the texts and the icon.
    fn head_h(&self) -> f32 {
        let texts = if self.lines() == 0 { 0.0 } else { self.lines() as f32 * LINE_H + 4.0 };
        if self.left > 20.0 { texts.max(20.0) } else { texts }
    }

    pub(super) fn height(&self) -> f32 {
        let lines = self.spots.last().map_or(0, |s| s.0 + 1) as f32;
        if self.below { self.head_h() + lines * OPTION_STEP + 2.0 } else { self.head_h().max(if lines > 0.0 { OPTION_H + 4.0 } else { 0.0 }) }
    }
}

fn pill_colour(tone: Tone) -> u32 {
    match tone {
        Tone::Ink => INFO,
        Tone::Muted => 0xFF6B5B3E,
        Tone::Good => GOOD,
        Tone::Bad => BAD,
        Tone::Off => 0xFF6A6558,
        Tone::Title => 0xFF8A5A00,
    }
}

fn tile_columns(n: usize, w: f32) -> usize {
    if w < LIST[2] && n > 2 { 2 } else { n.max(1) }
}

fn tile_h(tiles: &[Tile]) -> f32 {
    if tiles.iter().any(|t| t.pct.is_some()) { TILE_BAR_H } else { TILE_H }
}

pub(super) fn tiles_height(tiles: &[Tile], w: f32) -> f32 {
    let lines = tiles.len().div_ceil(tile_columns(tiles.len(), w)).max(1);
    lines as f32 * (tile_h(tiles) + TILE_GAP) - 1.0
}

/// The rows of a list that are drawn at `scroll`: a section's title waits until its first row fits under it.
pub(super) fn shown_rows(header: impl Fn(usize) -> bool, geom: &ListGeom, scroll: usize) -> std::ops::Range<usize> {
    let mut shown = geom.window(scroll);
    while shown.len() > 1 && shown.end < geom.rows && header(shown.end - 1) {
        shown.end -= 1;
    }
    shown
}

impl C<'_> {
    /// A light card with a thin edge.
    pub(super) fn panel(&mut self, rect: Rect) {
        self.fill(rect, WELL);
        self.frame(rect, EDGE);
    }

    /// The panels behind the visible sections of a list, drawn before its rows. Returns the rows to draw.
    pub(super) fn section_panels(&mut self, header: impl Fn(usize) -> bool, geom: &ListGeom, scroll: usize) -> std::ops::Range<usize> {
        let shown = shown_rows(&header, geom, scroll);
        let [x, top, w, _] = geom.rect;
        let mut open = (0..shown.start).any(&header).then_some(top);
        let mut end = top;
        let mut panels = Vec::new();
        for i in shown.clone() {
            let Some(r) = geom.row_rect(i, scroll) else { continue };
            if header(i) {
                panels.extend(open.replace(r[1] + HEADER_GAP).map(|from| (from, end)));
            }
            end = r[1] + r[3];
        }
        panels.extend(open.map(|from| (from, end)));
        for (from, to) in panels {
            if to - from > 2.0 {
                self.panel([x - PANEL_OUT, from, w + 2.0 * PANEL_OUT, to - from]);
            }
        }
        shown
    }

    /// What the `k`th card or option of a row sends.
    fn cell(&self, row: usize, k: usize, right: bool) -> Target {
        let (act, row) = self.presses.get(k).copied().unwrap_or((Act::Cell, (row * MAX_OPTIONS + k) as u16));
        Target::Send(self.id(act, row).with_right(right))
    }

    /// A section's title on its band.
    pub(super) fn section_title(&mut self, text: &str, [x, y, w, h]: Rect) {
        let band = [x - PANEL_OUT, y + HEADER_GAP, w + 2.0 * PANEL_OUT, h - HEADER_GAP];
        self.fill(band, 0x28B8860B);
        self.fill([band[0], y + h - 1.0, band[2], 1.0], EDGE);
        for (i, line) in self.wrap(text, w).iter().enumerate() {
            self.text(line, x + 1.0, y + HEADER_GAP + 3.0 + i as f32 * LINE_H, TITLE, false);
        }
    }

    pub(super) fn section_title_h(&self, text: &str, w: f32) -> f32 {
        self.wrap(text, w).len().max(1) as f32 * LINE_H + HEADER_GAP + 4.0
    }

    /// A question mark that says the text before it explains itself under the pointer.
    pub(super) fn help_mark(&mut self, x: f32, y: f32) {
        self.fill([x, y - 1.0, 9.0, 9.0], 0x283B2F1A);
        self.text("?", x + 2.0, y, MUTED, false);
    }

    pub(super) fn tiles_row(&mut self, tiles: &[Tile], row: usize, [x, y, w, _]: Rect) {
        let columns = tile_columns(tiles.len(), w);
        let cw = ((w - TILE_GAP * (columns - 1) as f32) / columns as f32).floor();
        let h = tile_h(tiles);
        for (k, t) in tiles.iter().enumerate() {
            // The last card alone on its line takes the whole line.
            let cw = if columns > 1 && k % columns == 0 && k + 1 == tiles.len() { w } else { cw };
            let rect = [x + (k % columns) as f32 * ((w + TILE_GAP) / columns as f32).floor(), y + 1.0 + (k / columns) as f32 * (h + TILE_GAP), cw, h];
            let target = self.cell(row, k, false);
            self.panel(rect);
            if t.act {
                self.fill([rect[0] + 1.0, rect[1] + h - 2.0, cw - 2.0, 1.0], 0x80B8860B);
                let pressed = matches!(target, Target::Send(id) if self.env.pressed == Some(id.encode()));
                if pressed {
                    self.fill(rect, 0x30000000);
                } else if self.hovered(rect) {
                    self.fill(rect, 0x50FFFFFF);
                    self.frame(rect, GOLD);
                }
            }
            self.icon(&t.icon, rect[0] + 4.0, rect[1] + ((h - 16.0) / 2.0).floor(), 16.0);
            let tx = rect[0] + if t.icon.is_empty() { 5.0 } else { 24.0 };
            let tw = rect[0] + cw - 3.0 - tx;
            let (label, value) = (self.capital(&t.label), self.capital(&t.value));
            if value.is_empty() {
                self.table_cell(&label, tx, rect[1] + ((h - 8.0) / 2.0).floor(), tw, colour(t.tone));
            } else {
                self.table_cell(&label, tx, rect[1] + 3.0, tw, MUTED);
                self.table_cell(&value, tx, rect[1] + 13.0, tw, colour(t.tone));
            }
            if let Some(pct) = t.pct {
                self.bar([tx, rect[1] + 23.0, tw, 5.0], f32::from(pct) / 100.0, bar_colour(t.tone));
            }
            let mut tip = if value.is_empty() { label } else { format!("{label}: {value}") };
            if let Some(more) = t.tip.as_ref().map(|t| self.txt(t)).filter(|t| !t.is_empty()) {
                tip.push('\n');
                tip.push_str(&more);
            }
            self.hit(rect, if t.act { target } else { Target::Info }, true, Some(tip));
        }
    }

    pub(super) fn choice_fit(&self, w: f32, icon: &str, title: &Txt, sub: &Txt, options: &[RowButton]) -> ChoiceFit {
        let (title, sub) = (self.capital(title), self.capital(sub));
        let bare = title.is_empty() && sub.is_empty();
        let left = if !icon.is_empty() { 22.0 } else if bare { 0.0 } else { 2.0 };
        let widths: Vec<f32> = options.iter().map(|o| (self.w(&self.capital(&o.label)) + 10.0).ceil().clamp(OPTION_H, w - left)).collect();
        let total = widths.iter().sum::<f32>() + OPTION_GAP * widths.len().saturating_sub(1) as f32;
        let needed = self.w(&title).max(self.w(&sub));
        let beside = w - left - total - 8.0;
        let below = !options.is_empty() && (bare || beside < needed.min(NAME_MIN));
        let text_w = if options.is_empty() || below { w - left - 2.0 } else { beside };
        let mut spots = Vec::with_capacity(widths.len());
        if below {
            let (mut line, mut x) = (0, left);
            for bw in widths {
                if x > left && x + bw > w {
                    line += 1;
                    x = left;
                }
                spots.push((line, x, bw));
                x += bw + OPTION_GAP;
            }
        } else {
            let mut x = w - total;
            for bw in widths {
                spots.push((0, x, bw));
                x += bw + OPTION_GAP;
            }
        }
        let wrapped = |s: &str| if s.is_empty() { Vec::new() } else { self.wrap(s, text_w) };
        ChoiceFit { left, text_w, title: wrapped(&title), sub: wrapped(&sub), spots, below }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn choice_row(&mut self, icon: &str, title: &Txt, sub: &Txt, tone: Tone, options: &[RowButton], tip: Option<&Txt>, row: usize, [x, y, w, h]: Rect) {
        let fit = self.choice_fit(w, icon, title, sub, options);
        let head_h = if fit.below { fit.head_h() } else { h.max(fit.head_h()) };
        self.icon(icon, x + 2.0, y + ((head_h - 16.0) / 2.0).floor(), 16.0);
        let tx = x + fit.left;
        let mut ty = y + ((head_h - fit.lines() as f32 * LINE_H + 2.0) / 2.0).floor();
        let title_y = ty;
        for (line, argb) in fit.title.iter().map(|l| (l, INK)).chain(fit.sub.iter().map(|l| (l, colour(tone)))) {
            self.text(line, tx, ty, argb, false);
            ty += LINE_H;
        }
        if let Some(tip) = tip.map(|t| self.txt(t)).filter(|t| !t.is_empty()) {
            let first = fit.title.first().map_or(0.0, |l| self.w(l));
            if fit.title.len() == 1 && first + 12.0 <= fit.text_w {
                self.help_mark(tx + first + 3.0, title_y);
            }
            self.info([x, y, fit.left + fit.text_w, head_h], format!("{}\n{tip}", self.capital(title)));
        }
        for (k, (option, &(line, ox, bw))) in options.iter().zip(&fit.spots).enumerate() {
            let oy = if fit.below { y + head_h + line as f32 * OPTION_STEP } else { y + ((h - OPTION_H) / 2.0).floor() };
            let target = self.cell(row, k, option.right);
            self.option([x + ox, oy, bw, OPTION_H], option, target);
        }
    }

    /// A small flat button; the chosen one is gold.
    pub(super) fn option(&mut self, rect: Rect, option: &RowButton, target: Target) {
        let label = self.capital(&option.label);
        let enabled = option.enabled;
        let pressed = matches!(target, Target::Send(id) if enabled && self.env.pressed == Some(id.encode()));
        self.fill(rect, if option.marked { 0xFFE8C95A } else if enabled { 0xFFE9DDBE } else { 0x18000000 });
        self.frame(rect, if option.marked { GOLD } else if enabled { 0x903B2F1A } else { 0x303B2F1A });
        if pressed {
            self.fill(rect, 0x30000000);
        } else if enabled && self.hovered(rect) {
            self.fill(rect, 0x38B8860B);
        }
        let room = rect[2] - 4.0;
        let fits = self.w(&label) <= room;
        let argb = if enabled { INK } else { OFF };
        if fits {
            self.center(&label, rect[0] + 2.0, room, rect[1] + 3.0, argb, false);
        } else {
            self.table_cell(&label, rect[0] + 2.0, rect[1] + 3.0, room, argb);
        }
        let tip = option.tip.as_ref().map(|t| self.txt(t)).filter(|t| !t.is_empty()).or_else(|| (!enabled).then(|| self.key("ui.foundry_settlements.no_rights")));
        let tip = match (fits, tip) {
            (true, tip) => tip,
            (false, Some(tip)) => Some(format!("{label}\n{tip}")),
            (false, None) => Some(label),
        };
        self.hit(rect, target, enabled, tip);
    }

    /// Where each badge stands on a row `w` wide. One wider than the row stands alone and takes as many lines as it needs.
    fn pill_spots(&self, pills: &[Pill], w: f32) -> Vec<Rect> {
        let (mut x, mut y, mut below) = (2.0, 0.0, PILL_STEP);
        pills
            .iter()
            .map(|p| {
                let label = self.capital(&p.label);
                let pw = (self.w(&label) + 8.0).ceil().min(w - 4.0);
                if x > 2.0 && x + pw > w - 2.0 {
                    (x, y) = (2.0, y + below);
                }
                let h = PILL_H + (self.wrap(&label, w - 12.0).len().max(1) - 1) as f32 * LINE_H;
                let spot = [x, y, pw, h];
                x += pw + PILL_GAP;
                below = h + PILL_STEP - PILL_H;
                spot
            })
            .collect()
    }

    pub(super) fn pills_height(&self, pills: &[Pill], w: f32) -> f32 {
        self.pill_spots(pills, w).last().map_or(0.0, |s| s[1] + s[3] + PILL_STEP - PILL_H) + 3.0
    }

    pub(super) fn pills_row(&mut self, pills: &[Pill], [x, y, w, _]: Rect) {
        for (pill, [px, py, pw, ph]) in pills.iter().zip(self.pill_spots(pills, w)) {
            self.pill(pill, [x + px, y + 2.0 + py, pw, ph]);
        }
    }

    /// One badge with its tooltip.
    fn pill(&mut self, pill: &Pill, rect: Rect) {
        let label = self.capital(&pill.label);
        let cut = if rect[3] > PILL_H {
            self.badge_back(pill.tone, rect);
            for (i, line) in self.wrap(&label, rect[2] - 8.0).iter().enumerate() {
                self.text(line, rect[0] + 4.0, rect[1] + 2.0 + i as f32 * LINE_H, WHITE, false);
            }
            false
        } else {
            self.badge(pill, rect)
        };
        let tip = pill.tip.as_ref().map(|t| self.txt(t)).filter(|t| !t.is_empty());
        if cut || tip.is_some() {
            self.info(rect, tip.map_or_else(|| label.clone(), |tip| format!("{label}\n{tip}")));
        }
    }

    /// A badge's back: its tone's colour, the corners cut.
    fn badge_back(&mut self, tone: Tone, [x, y, w, h]: Rect) {
        let argb = pill_colour(tone);
        self.fill([x + 1.0, y, w - 2.0, h], argb);
        self.fill([x, y + 1.0, 1.0, h - 2.0], argb);
        self.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], argb);
    }

    /// A badge on one line, white on its tone's colour. Whether its text was cut.
    pub(super) fn badge(&mut self, pill: &Pill, rect: Rect) -> bool {
        let label = self.capital(&pill.label);
        self.badge_back(pill.tone, rect);
        let [x, y, w, _] = rect;
        self.table_cell(&label, x + 4.0, y + 2.0, w - 8.0 + 0.99, WHITE)
    }

    pub(super) fn empty_height(&self, icon: &str, title: &Txt, hint: &Txt, w: f32) -> f32 {
        let lines = self.wrap(&self.txt(title), w - 20.0).len() + self.wrap(&self.txt(hint), w - 20.0).len();
        lines as f32 * LINE_H + if icon.is_empty() { 12.0 } else { 32.0 }
    }

    pub(super) fn empty_row(&mut self, icon: &str, title: &Txt, hint: &Txt, [x, y, w, _]: Rect) {
        let mut ty = y + 6.0;
        if !icon.is_empty() {
            self.icon(icon, x + ((w - 16.0) / 2.0).floor(), ty, 16.0);
            ty += 20.0;
        }
        for (text, argb) in [(title, INK), (hint, MUTED)] {
            for line in self.wrap(&self.txt(text), w - 20.0) {
                self.center(&line, x + 10.0, w - 20.0, ty, argb, false);
                ty += LINE_H;
            }
        }
    }
}

/// A bar's colour: a figure without a judgement is blue.
pub(super) fn bar_colour(tone: Tone) -> u32 {
    match tone {
        Tone::Good => GOOD,
        Tone::Bad => BAD,
        Tone::Title => GOLD,
        Tone::Off => OFF,
        Tone::Ink | Tone::Muted => INFO,
    }
}
