//! The windows' geometry and textures: MineColonies' town hall book (`windowtownhall.xml`,
//! `layoutcitizens.xml`, `layoutpermissions.xml`) as constants. All rectangles are `[x, y, w, h]` in GUI
//! pixels from the window's top left. The compose step (`compose.rs`) and the offline preview use
//! these same numbers.
//!
//! MineColonies' window is 524 x 290 with the 374 x 243 book at x 75; its tab ribbons sit left of
//! the book and their hover labels reach 17 pixels left of the window. Foundry shifts every x by
//! 17 so nothing is outside the window (468 wide), and keeps y.

use super::list::Rect;

/// The sprite namespace/path the textures are registered under (`assets/<ns>/textures/gui/window/`).
pub const SPRITE_DIR: &str = "foundry_settlements:gui/window/";

/// The town hall window.
pub const TOWN_SIZE: [f32; 2] = [468.0, 243.0];
pub const TOWN_BOOK: Rect = [92.0, 0.0, 374.0, 243.0];
/// The prison and arrest windows: just the book.
pub const BOOK_SIZE: [f32; 2] = [374.0, 243.0];
pub const BOOK_ONLY: Rect = [0.0, 0.0, 374.0, 243.0];

/// A page of the book: its content's left edge and width, from the book's left (MineColonies: the left
/// page's content starts at 25 and the right page's at 201, both 148 wide).
pub const LEFT_PAGE: f32 = 25.0;
pub const RIGHT_PAGE: f32 = 201.0;
pub const PAGE_W: f32 = 148.0;
/// Where a page's title sits and where its content starts, from the top.
pub const TITLE_Y: f32 = 26.0;
pub const CONTENT_Y: f32 = 48.0;

/// The side tabs (MineColonies: ribbons 31 x 14 at x 56 from y 73, every 24 px; wax icons 17 x 17 at x 62;
/// the hover label 104 x 14 at x -17).
/// The ribbon textures down the strip, by place.
pub const TAB_RIBBONS: [u8; 6] = [1, 4, 3, 2, 5, 6];
pub const TAB_STEP: f32 = 24.0;
pub const TAB_Y: f32 = 73.0;
/// The lowest a ribbon's press may reach, above the book cover's edge.
pub const TAB_BOTTOM: f32 = 238.0;
pub const TAB_RIBBON: [f32; 2] = [31.0, 14.0];
pub const TAB_RIBBON_DX: f32 = -19.0;
pub const TAB_ICON_DX: f32 = -13.0;
pub const TAB_ICON_DY: f32 = -2.0;
pub const TAB_EXT: [f32; 2] = [104.0, 14.0];
pub const TAB_EXT_X: f32 = 0.0;

/// A strip's distance between tabs: `step`, closer when `n` tabs `h` high from `top` would pass `bottom`.
pub fn strip_step(n: usize, step: f32, top: f32, h: f32, bottom: f32) -> f32 {
    step.min(((bottom - top - h) / n.saturating_sub(1).max(1) as f32).floor())
}

/// Buttons: the textures are `builderhut/builder_button_*`; a button's width picks its texture.
pub const BUTTON_H: f32 = 17.0;
/// A list's scrollbar column: arrow buttons 14 x 15 above and below a track 6 wide.
pub const ARROW: [f32; 2] = [14.0, 15.0];
pub const TRACK_W: f32 = 6.0;

/// Text colours (MineColonies draws black on its paper).
pub const INK: u32 = 0xFF1B1409;
pub const TITLE: u32 = 0xFF6E1B1B;
pub const MUTED: u32 = 0xFF6B5B3E;
pub const OFF: u32 = 0xFF8A8472;
/// A disabled button's label: about 4.5:1 on the grey of the `_disabled` button textures.
pub const OFF_LABEL: u32 = 0xFF100C06;
pub const WHITE: u32 = 0xFFFFFFFF;
pub const GOOD: u32 = 0xFF2E6B2E;
pub const BAD: u32 = 0xFF9B1C1C;

/// A texture file under `textures/gui/window/` and its size in pixels.
pub const TEXTURES: &[(&str, [f32; 2])] = &[
    ("townhall_book", [374.0, 243.0]),
    ("bookmark_short_ribbon_01", [31.0, 14.0]),
    ("bookmark_short_ribbon_02", [31.0, 14.0]),
    ("bookmark_short_ribbon_03", [31.0, 15.0]),
    ("bookmark_short_ribbon_04", [31.0, 14.0]),
    ("bookmark_short_ribbon_05", [31.0, 14.0]),
    ("bookmark_short_ribbon_06", [31.0, 14.0]),
    ("bookmark_medium_ribbon_01", [104.0, 14.0]),
    ("bookmark_medium_ribbon_02", [104.0, 14.0]),
    ("bookmark_medium_ribbon_03", [104.0, 14.0]),
    ("bookmark_medium_ribbon_04", [104.0, 14.0]),
    ("bookmark_medium_ribbon_05", [104.0, 14.0]),
    ("bookmark_medium_ribbon_06", [104.0, 14.0]),
    ("red_wax_home", [17.0, 17.0]),
    ("red_wax_citizens", [17.0, 17.0]),
    ("red_wax_permissions", [17.0, 17.0]),
    ("red_wax_work_orders", [17.0, 17.0]),
    ("red_wax_information", [17.0, 17.0]),
    ("red_wax_actions", [17.0, 17.0]),
    ("red_wax_work", [17.0, 17.0]),
    ("happy_icon", [16.0, 16.0]),
    ("satisfied_icon", [16.0, 16.0]),
    ("unsatisfied_icon", [16.0, 16.0]),
    ("unhappy_icon", [16.0, 16.0]),
    ("green_icon", [24.0, 24.0]),
    ("red_icon", [24.0, 24.0]),
    ("builder_button_mini", [14.0, 15.0]),
    ("builder_button_mini_disabled", [14.0, 15.0]),
    ("builder_button_very_small", [29.0, 16.0]),
    ("builder_button_very_small_disabled", [29.0, 15.0]),
    ("builder_button_quite_small", [44.0, 16.0]),
    ("builder_button_quite_small_disabled", [44.0, 16.0]),
    ("builder_button_small", [64.0, 17.0]),
    ("builder_button_small_disabled", [64.0, 17.0]),
    ("builder_button_medium", [86.0, 17.0]),
    ("builder_button_medium_disabled", [86.0, 17.0]),
    ("builder_button_medium_large", [129.0, 17.0]),
    ("builder_button_medium_large_disabled", [129.0, 17.0]),
    ("builder_button_large", [169.0, 17.0]),
    ("builder_button_large_disabled", [169.0, 17.0]),
    // The paper windows (hut window, body sheet): the wide page, its header sketch, the module tabs and icons.
    ("builder_paper_wide2", [400.0, 244.0]),
    ("builder_sketch_left", [6.0, 15.0]),
    ("builder_sketch_center", [154.0, 15.0]),
    ("builder_sketch_right", [6.0, 15.0]),
    ("tab_left_side1", [32.0, 26.0]),
    ("tab_left_side2", [32.0, 26.0]),
    ("tab_left_side3", [32.0, 26.0]),
    ("tab_left_side4", [32.0, 26.0]),
    ("info", [20.0, 20.0]),
    ("workers", [20.0, 20.0]),
    ("stats", [20.0, 20.0]),
    ("settings", [20.0, 20.0]),
    ("requests", [20.0, 20.0]),
    ("main", [20.0, 20.0]),
    ("happiness", [20.0, 20.0]),
    ("inventory", [20.0, 20.0]),
    ("family", [20.0, 20.0]),
    // The research window (`textures/gui/research/`).
    ("research_button_medium_blue", [175.0, 21.0]),
    ("research_button_medium_light_gray", [175.0, 21.0]),
    ("research_button_medium_light_green", [175.0, 21.0]),
    ("icon_start", [16.0, 16.0]),
    ("icon_check", [16.0, 16.0]),
    ("locked_icon_light_gray", [32.0, 32.0]),
    ("room_stat_impressiveness", [16.0, 16.0]),
    ("room_stat_beauty", [16.0, 16.0]),
    ("room_stat_space", [16.0, 16.0]),
    ("room_stat_clean", [16.0, 16.0]),
];

/// A texture's size, or `None` for a name that isn't registered.
pub fn texture_size(name: &str) -> Option<[f32; 2]> {
    TEXTURES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// The button texture of a width: (file, height). The widths MineColonies makes buttons in.
pub fn button_texture(w: f32, enabled: bool) -> (&'static str, f32) {
    let (name, h) = match w as u32 {
        0..=21 => ("builder_button_mini", 15.0),
        22..=36 => ("builder_button_very_small", 16.0),
        37..=54 => ("builder_button_quite_small", 16.0),
        55..=75 => ("builder_button_small", 17.0),
        76..=107 => ("builder_button_medium", 17.0),
        108..=148 => ("builder_button_medium_large", 17.0),
        _ => ("builder_button_large", 17.0),
    };
    let file = match (name, enabled) {
        ("builder_button_mini", true) => "builder_button_mini",
        ("builder_button_mini", false) => "builder_button_mini_disabled",
        ("builder_button_very_small", true) => "builder_button_very_small",
        ("builder_button_very_small", false) => "builder_button_very_small_disabled",
        ("builder_button_quite_small", true) => "builder_button_quite_small",
        ("builder_button_quite_small", false) => "builder_button_quite_small_disabled",
        ("builder_button_small", true) => "builder_button_small",
        ("builder_button_small", false) => "builder_button_small_disabled",
        ("builder_button_medium", true) => "builder_button_medium",
        ("builder_button_medium", false) => "builder_button_medium_disabled",
        ("builder_button_medium_large", true) => "builder_button_medium_large",
        ("builder_button_medium_large", false) => "builder_button_medium_large_disabled",
        (_, true) => "builder_button_large",
        (_, false) => "builder_button_large_disabled",
    };
    (file, h)
}
