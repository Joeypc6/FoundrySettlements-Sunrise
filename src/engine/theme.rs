//! The Sunrise launcher's look (its default "Dawn" theme: warm dark glass, a sunrise sky, an orange accent), so the
//! Colony screen matches the launcher, the website and Sunny Lyrics.
//!
//! Copied from Sunny Lyrics' `src/game/theme.rs` (also Joeypc6's mod), unchanged. Colours as
//! the launcher's `themes.rs` and `paint.rs` define them; drawn with plain fills and gradients.

use mod_api::*;

/// The sky behind the window, top to bottom.
pub const SKY: [u32; 6] = [0x1F1A1C, 0x2C2427, 0x3B2F2E, 0x5A4034, 0x8F5E3E, 0xD9935A];
/// Glass card and its raised (selected) shade.
pub const CARD: u32 = 0x362C2F;
#[allow(dead_code)]
pub const CARD_RAISED: u32 = 0x43373A;
const CARD_ALPHA: f32 = 0.88;
/// Hairlines: a warm light at 12 %.
pub const STROKE: u32 = 0xF7C9A2;
/// The accent (fills, the Play button) and its light shade (text, rings, bars).
pub const ACCENT: u32 = 0xB4552F;
pub const ACCENT_HI: u32 = 0xF4B98C;
pub const TEXT: u32 = 0xFBF1E6;
pub const TEXT2: u32 = 0xEADCCF;
pub const MUTED: u32 = 0xD2C1B6;

pub fn argb(rgb: u32, alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (rgb & 0xFF_FFFF)
}

/// A glass card: the Dawn card colour with a 1 px warm hairline and slightly cut corners, at `alpha` (0..1).
pub fn card(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let fill = argb(CARD, CARD_ALPHA * a);
    d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], fill);
    let edge = argb(STROKE, 0.22 * a);
    d.fill([x + 2.0, y, w - 4.0, 1.0], edge);
    d.fill([x + 2.0, y + h - 1.0, w - 4.0, 1.0], edge);
    d.fill([x, y + 2.0, 1.0, h - 4.0], edge);
    d.fill([x + w - 1.0, y + 2.0, 1.0, h - 4.0], edge);
    // The corner pixels, so the hairline turns the corner.
    for [cx, cy] in [[x + 1.0, y + 1.0], [x + w - 2.0, y + 1.0], [x + 1.0, y + h - 2.0], [x + w - 2.0, y + h - 2.0]] {
        d.fill([cx, cy, 1.0, 1.0], edge);
    }
}

/// The sunrise sky in `rect`: the six stops as five vertical gradients.
pub fn sky(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], alpha: f32) {
    let band = h / (SKY.len() - 1) as f32;
    for i in 0..SKY.len() - 1 {
        let top = y + band * i as f32;
        let bottom = if i == SKY.len() - 2 { y + h } else { (top + band).round() };
        d.fill_gradient([x, top.round(), w, bottom - top.round()], argb(SKY[i], alpha), argb(SKY[i + 1], alpha));
    }
}

/// The accent title bar: a gradient from the light accent to the accent, with a soft glow line under it.
pub fn title_bar(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    d.fill_gradient([x, y, w, h], argb(0xC8693F, 1.0), argb(ACCENT, 1.0));
    d.fill([x, y, w, 1.0], argb(ACCENT_HI, 0.55));
    d.fill([x, y + h, w, 1.0], argb(0x000000, 0.35));
}

/// A section heading: light-accent caps text over a hairline.
#[allow(dead_code)]
pub fn heading(d: &mut dyn DrawContext, [x, y]: [f32; 2], w: f32, text: &str) {
    d.text(text, [x, y], argb(ACCENT_HI, 1.0), false);
    d.fill([x, y + 9.0, w, 1.0], argb(STROKE, 0.18));
}
