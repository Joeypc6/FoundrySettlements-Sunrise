//! A scrollable list's geometry: which rows show, where, and the scrollbar. The scroll offset is the
//! first visible row and lives on the client (the server only restores it on a redraw).

/// `[x, y, w, h]`.
pub type Rect = [f32; 4];

pub fn inside(r: Rect, at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListGeom {
    /// The area the rows show in.
    pub rect: Rect,
    pub row_h: f32,
    pub rows: usize,
}

impl ListGeom {
    /// How many whole rows fit.
    pub fn visible(&self) -> usize {
        if self.row_h <= 0.0 {
            return 0;
        }
        ((self.rect[3] / self.row_h).floor() as usize).max(1)
    }

    pub fn max_scroll(&self) -> usize {
        self.rows.saturating_sub(self.visible())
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
        first..(first + self.visible()).min(self.rows)
    }

    /// The rectangle row `row` takes at `scroll` (`None` while scrolled out of view).
    pub fn row_rect(&self, row: usize, scroll: usize) -> Option<Rect> {
        let w = self.window(scroll);
        w.contains(&row).then(|| [self.rect[0], self.rect[1] + (row - w.start) as f32 * self.row_h, self.rect[2], self.row_h])
    }

    /// The row under `at` (list coordinates as the rect's), if any.
    pub fn row_at(&self, at: [f32; 2], scroll: usize) -> Option<usize> {
        if !inside(self.rect, at) {
            return None;
        }
        let w = self.window(scroll);
        let row = w.start + ((at[1] - self.rect[1]) / self.row_h) as usize;
        w.contains(&row).then_some(row)
    }

    /// The scrollbar's thumb inside `track` (the whole track when everything is visible).
    pub fn thumb(&self, track: Rect, scroll: usize) -> Rect {
        let max = self.max_scroll();
        if max == 0 || self.rows == 0 {
            return track;
        }
        let share = self.visible() as f32 / self.rows as f32;
        let h = (track[3] * share).max(8.0).min(track[3]);
        let y = track[1] + (track[3] - h) * (self.clamp(scroll as i64) as f32 / max as f32);
        [track[0], y, track[2], h]
    }

    /// A press on the track: a page up (-) or down (+) by where the thumb is; 0 on the thumb itself.
    pub fn track_page(&self, track: Rect, at: [f32; 2], scroll: usize) -> i64 {
        let thumb = self.thumb(track, scroll);
        if at[1] < thumb[1] {
            -(self.visible() as i64)
        } else if at[1] >= thumb[1] + thumb[3] {
            self.visible() as i64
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
