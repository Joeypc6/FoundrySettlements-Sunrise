//! A scrollable list's geometry: which rows show, where, and the scrollbar. The scroll offset is the
//! first visible row and lives on the client (the server only restores it on a redraw).

/// `[x, y, w, h]`.
pub type Rect = [f32; 4];

pub fn inside(r: Rect, at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListGeom {
    /// The area the rows show in.
    pub rect: Rect,
    pub row_h: f32,
    pub rows: usize,
    /// Per-row heights when rows wrap and grow (empty means every row has `row_h`).
    pub heights: Vec<f32>,
}

impl ListGeom {
    pub fn fixed(rect: Rect, row_h: f32, rows: usize) -> Self {
        Self { rect, row_h, rows, heights: Vec::new() }
    }

    pub fn variable(rect: Rect, row_h: f32, heights: Vec<f32>) -> Self {
        let rows = heights.len();
        Self { rect, row_h, rows, heights }
    }

    pub fn row_height(&self, row: usize) -> f32 {
        self.heights.get(row).copied().unwrap_or(self.row_h)
    }

    /// How many whole rows fit (from row 0 when heights vary).
    pub fn visible(&self) -> usize {
        if self.heights.is_empty() {
            if self.row_h <= 0.0 {
                return 0;
            }
            ((self.rect[3] / self.row_h).floor() as usize).max(1)
        } else {
            self.visible_at(0)
        }
    }

    /// How many whole rows fit starting at `scroll`.
    pub fn visible_at(&self, scroll: usize) -> usize {
        if self.heights.is_empty() {
            return self.visible();
        }
        if scroll >= self.rows {
            return 0;
        }
        let mut used = 0.0;
        let mut count = 0;
        for &h in &self.heights[scroll..] {
            if count > 0 && used + h > self.rect[3] {
                break;
            }
            used += h;
            count += 1;
        }
        count.max(1)
    }

    pub fn max_scroll(&self) -> usize {
        if self.heights.is_empty() {
            return self.rows.saturating_sub(self.visible());
        }
        if self.rows == 0 {
            return 0;
        }
        let mut used = 0.0;
        let mut first = self.rows;
        for (i, &h) in self.heights.iter().enumerate().rev() {
            if first < self.rows && used + h > self.rect[3] {
                break;
            }
            used += h;
            first = i;
        }
        first
    }

    pub fn clamp(&self, scroll: i64) -> usize {
        scroll.clamp(0, self.max_scroll() as i64) as usize
    }

    /// The scroll after `delta` rows (positive: down), clamped.
    pub fn scrolled(&self, scroll: usize, delta: i64) -> usize {
        self.clamp(scroll as i64 + delta)
    }

    /// The rows drawn at `scroll`: first (inclusive) to last (exclusive).
    pub fn window(&self, scroll: usize) -> std::ops::Range<usize> {
        let first = self.clamp(scroll as i64);
        first..(first + self.visible_at(first)).min(self.rows)
    }

    /// Where row `row` shows at `scroll` (`None` while scrolled out of view), cut off at the list's bottom.
    pub fn row_rect(&self, row: usize, scroll: usize) -> Option<Rect> {
        let w = self.window(scroll);
        if !w.contains(&row) {
            return None;
        }
        let y = if self.heights.is_empty() {
            self.rect[1] + (row - w.start) as f32 * self.row_h
        } else {
            self.rect[1] + self.heights[w.start..row].iter().sum::<f32>()
        };
        Some([self.rect[0], y, self.rect[2], self.row_height(row).min(self.rect[1] + self.rect[3] - y)])
    }

    /// The row under `at` (list coordinates as the rect's), if any.
    pub fn row_at(&self, at: [f32; 2], scroll: usize) -> Option<usize> {
        if !inside(self.rect, at) {
            return None;
        }
        let w = self.window(scroll);
        if self.heights.is_empty() {
            let row = w.start + ((at[1] - self.rect[1]) / self.row_h) as usize;
            return w.contains(&row).then_some(row);
        }
        let mut y = self.rect[1];
        for row in w {
            let h = self.row_height(row);
            if at[1] < y + h {
                return Some(row);
            }
            y += h;
        }
        None
    }

    /// The scrollbar's thumb inside `track` (the whole track when everything is visible).
    pub fn thumb(&self, track: Rect, scroll: usize) -> Rect {
        let max = self.max_scroll();
        if max == 0 || self.rows == 0 {
            return track;
        }
        let share = if self.heights.is_empty() {
            self.visible() as f32 / self.rows as f32
        } else {
            let total: f32 = self.heights.iter().sum();
            (self.rect[3] / total.max(self.rect[3])).min(1.0)
        };
        let h = (track[3] * share).max(8.0).min(track[3]);
        let y = track[1] + (track[3] - h) * (self.clamp(scroll as i64) as f32 / max as f32);
        [track[0], y, track[2], h]
    }

    /// A press on the track: a page up (-) or down (+) by where the thumb is; 0 on the thumb itself.
    pub fn track_page(&self, track: Rect, at: [f32; 2], scroll: usize) -> i64 {
        let thumb = self.thumb(track, scroll);
        let page = self.visible_at(self.clamp(scroll as i64)) as i64;
        if at[1] < thumb[1] {
            -page
        } else if at[1] >= thumb[1] + thumb[3] {
            page
        } else {
            0
        }
    }
}

/// Rows a wheel turn moves (positive wheel is up: negative rows).
pub fn wheel_rows(wheel: f64) -> i64 {
    if wheel == 0.0 || !wheel.is_finite() {
        return 0;
    }
    let notches = wheel.abs().ceil().min(8.0) as i64;
    if wheel > 0.0 { -notches } else { notches }
}

/// `s` cut to fit `max_w` with an ellipsis (`measure` is the font's width of a string). A string
/// that fits is returned whole.
pub fn ellipsize(s: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(s) <= max_w {
        return s.to_owned();
    }
    let dots = "...";
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().collect::<String>() + dots;
        if measure(&cand) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out + dots
}
