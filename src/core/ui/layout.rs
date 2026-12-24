//! The windows' shared geometry and textures. All rectangles are `[x, y, w, h]` in GUI pixels from
//! the window's top left. The compose step (`compose.rs`) and the offline preview use these numbers.

/// The sprite namespace/path the textures are registered under (`assets/<ns>/textures/gui/window/`).
pub const SPRITE_DIR: &str = "foundry_settlements:gui/window/";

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
    ("flame", [7.0, 9.0]),
    ("flame_burning", [11.0, 9.0]),
    ("flame_small", [4.0, 6.0]),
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
    ("animals", [20.0, 20.0]),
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
