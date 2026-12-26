//! The drawn windows (every Foundry screen): the client's screen and the server's button Part.
//!
//! - Server: [`open`] sends the [`View`] as the blockless menu's opening bytes; a press comes back as
//!   a button id (`menu_button_valid`, then `menu_button`) which `screens::window_button` resolves
//!   against the targets the server kept, gates by rank and applies. The client decides nothing.
//! - Client: the screen factory decodes the view, keeps the scroll, and each frame runs
//!   `core::ui::compose` and executes its commands on the draw context. The wheel scrolls the list
//!   (`wheel`); a redraw after an action reopens the menu in place with the scroll restored.

use super::screens;
use crate::core::mobs::golems;
use crate::core::ui::compose::{self, Cmd, Env, Frame, StockFilter, StockSort, Target};
use crate::core::ui::ids::Id;
use crate::core::ui::layout::{SPRITE_DIR, texture_size};
use crate::core::ui::list::{inside, wheel_rows};
use crate::core::ui::research_search::{self, Search};
use crate::core::schedule::DayPlan;
use crate::core::ui::schedule::{ScheduleView, span_row};
use crate::core::ui::view::{Body, View};
use mod_api::client::hud_layout::PoseOp;
use mod_api::prelude::*;
use mod_api::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// The window's menu type (`data/foundry_settlements/sunrise/menu/window.json`).
pub const MENU: &str = "foundry_settlements:window";
/// How long a pressed button shows pressed (the redraw usually replaces the window sooner).
const PRESS_MS: u64 = 300;
/// Icons that are item models without an item, and the item that stands in until the model loads.
const MODEL_ICONS: [(&str, &str); 3] = [
    ("foundry_settlements:build_deconstruct", "minecraft:iron_pickaxe"),
    (golems::IRON_ICON, golems::IRON_BLOCK),
    (golems::SNOW_ICON, golems::SNOW_BLOCK),
];

// ---------------------------------------------------------------------------- server

static KEY: OnceLock<MenuKey> = OnceLock::new();

fn menu_key(host: &dyn Host) -> Option<MenuKey> {
    if let Some(k) = KEY.get() {
        return Some(*k);
    }
    let key = host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|id| id.as_str() == MENU))?;
    let _ = KEY.set(key);
    Some(key)
}

/// Opens (or, `InPlace`, redraws) the window for `view`. `Ok(None)`: another mod vetoed it.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, view: &View, replace: MenuReplace) -> Result<Option<MenuRef>, String> {
    let key = menu_key(&*host).ok_or_else(|| format!("the menu type {MENU} is not loaded"))?;
    let mut request = ModMenuOpen::new(key, crate::tr!("screen.foundry_settlements.window_title", "Foundry Settlements"));
    request.extra = view.encode();
    request.data = vec![0];
    request.replace = replace;
    player.open_mod_menu(host, request).map_err(|e| format!("{e:?}"))
}

/// The window's Part: a pressed button.
pub struct WindowPart;

#[mod_api::sunrise_part]
impl MenuPart for WindowPart {
    /// Only an id this window can send: a known action (the rows are checked against the server's own list
    /// when it is pressed).
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.block.is_none() && Id::decode(event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        if event.block.is_some() || event.context.pos.is_some() {
            return;
        }
        let (player, id) = (event.context.player, event.context.id);
        screens::window_button(event.subject.host(), player, id);
    }
}

// ---------------------------------------------------------------------------- client

/// One opening's state: the view, the scroll, the last press and what the last frame drew.
struct Ui {
    view: View,
    scroll: usize,
    /// (the pressed button's id, when).
    pressed: Option<(i32, u64)>,
    list: Option<compose::ListInfo>,
    pan: Option<compose::ColumnScroll>,
    hover: compose::build_palette::HoverScroll,
    stock_query: String,
    stock_sort: StockSort,
    search_focused: bool,
    viewport: [f32; 2],
    research_viewport: compose::research_map::Viewport,
    research_redraw_pending: bool,
    research_initialized: bool,
    research_drag_allowed: bool,
    research_jump_branch: Option<u8>,
    research_query: String,
    /// The topic Enter last went to, and whether the map still has to move there.
    research_match: Option<String>,
    research_match_pending: bool,
    paint: Option<Paint>,
}

/// A held brush over one row of the day plans; it goes to the server when the button is let go.
struct Paint {
    row: usize,
    scroll: usize,
    from: usize,
    to: usize,
    before: DayPlan,
}

impl Paint {
    /// Shows the row as it will be.
    fn show(&self, s: &mut ScheduleView) {
        if let (Some(row), Some(kind)) = (s.rows.get_mut(self.row), s.brush) {
            row.plan = self.before;
            row.plan.0[self.from.min(self.to)..=self.from.max(self.to)].fill(kind);
        }
    }
}

/// The window open on this client (the wheel hook has no handle on it).
static ACTIVE: Mutex<Option<Arc<Mutex<Ui>>>> = Mutex::new(None);
/// The first job column of the Work window, kept across the redraw after each click.
static COLUMN: AtomicUsize = AtomicUsize::new(0);
static LAST_CATEGORY: AtomicUsize = AtomicUsize::new(0);
static PALETTE_BACKGROUND: AtomicBool = AtomicBool::new(false);

pub fn last_category() -> u8 { LAST_CATEGORY.load(Ordering::Relaxed) as u8 }

fn pointer_at(palette: bool, origin: [f32; 2], at: [f32; 2]) -> [f32; 2] {
    if palette { [at[0] + origin[0], at[1] + origin[1]] } else { at }
}

pub fn is_build() -> bool {
    ACTIVE.lock().ok().and_then(|active| active.clone()).and_then(|ui| ui.lock().ok().map(|ui| ui.view.body.strip() == Some(crate::core::ui::registry::Window::Build))).unwrap_or(false)
}

pub fn render_pre(event: &ScreenRenderPreEvent<'_>) {
    if event.screen.menu != Some(MENU) { *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = None; }
    let palette = event.screen.menu == Some(MENU) && ACTIVE.lock().ok().and_then(|active| active.clone()).and_then(|ui| ui.lock().ok().map(|ui| matches!(ui.view.body, Body::BuildPalette(_)))).unwrap_or(false);
    PALETTE_BACKGROUND.store(palette, Ordering::Relaxed);
}

pub fn transparent_background(event: &ScreenTransparentBackgroundEvent<'_>) -> Flow {
    if event.screen == "inventory" && PALETTE_BACKGROUND.swap(false, Ordering::Relaxed) { Flow::Cancel } else { Flow::Continue }
}

/// The screen factory: decodes the opening bytes into a view; a bad one declines the opening.
pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let view = View::decode(open.extra)?;
    if let Body::BuildPalette(palette) = &view.body {
        if crate::core::build_menu::Category::from_u8(palette.category).is_some() { LAST_CATEGORY.store(usize::from(palette.category), Ordering::Relaxed); }
    }
    let previous = if matches!(view.body, Body::Research(_)) {
        ACTIVE.lock().ok().and_then(|active| active.clone()).and_then(|ui| ui.lock().ok().and_then(|ui| (ui.research_redraw_pending && matches!(ui.view.body, Body::Research(_))).then_some((ui.research_viewport, ui.viewport, ui.research_initialized, ui.research_jump_branch))))
    } else { None };
    let (research_viewport, previous_size, mut research_initialized, jump_branch) = previous.unwrap_or((compose::research_map::Viewport::default(), [427.0, 240.0], false, None));
    if matches!(&view.body, Body::Research(r) if Some(r.branch) == jump_branch && jump_branch.is_some()) { research_initialized = false; }
    let (research_query, research_match, research_match_pending, search_focused) = if matches!(view.body, Body::Research(_)) {
        ACTIVE.lock().ok().and_then(|active| active.clone()).and_then(|ui| ui.lock().ok().and_then(|ui| matches!(ui.view.body, Body::Research(_)).then(|| (ui.research_query.clone(), ui.research_match.clone(), ui.research_match_pending, ui.search_focused))))
    } else { None }.unwrap_or_default();
    let [width, height] = compose::size(view.kind());
    let ui = Arc::new(Mutex::new(Ui {
        scroll: usize::from(view.scroll),
        view,
        pressed: None,
        list: None,
        pan: None,
        hover: compose::build_palette::HoverScroll::default(),
        stock_query: String::new(),
        stock_sort: StockSort::Count,
        search_focused,
        viewport: previous_size,
        research_viewport,
        research_initialized,
        research_redraw_pending: false,
        research_drag_allowed: false,
        research_jump_branch: None,
        research_query,
        research_match,
        research_match_pending,
        paint: None,
    }));
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(ui.clone());
    let layout = MenuScreenLayout {
        width,
        height,
        // The menu type has one hidden slot and no use for the player's: both are put out of reach.
        slots: vec![None],
        inventory_x: -100_000.0,
        inventory_y: -100_000.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    // The one transform of draw and click: the origin and the pointer from it of a window that had to shrink.
    fn placed(ui: &Arc<Mutex<Ui>>, origin: [f32; 2], at: [f32; 2], gui: [i32; 2]) -> ([f32; 2], [f32; 2]) {
        let to = ui.lock().map_or(origin, |ui| compose::paper_origin(&ui.view, origin, gui.map(|v| v as f32)));
        (to, [at[0] + origin[0] - to[0], at[1] + origin[1] - to[1]])
    }
    let (draw_ui, click_ui) = (ui.clone(), ui);
    Some(
        MenuScreen::new(layout)
            .with_draw(move |host, frame, ctx| {
                let (origin, at) = placed(&draw_ui, frame.origin, frame.at, frame.gui_size);
                draw(&draw_ui, host, origin, at, frame.pointer, frame.gui_size, ctx)
            })
            .with_click(move |host, frame, right| {
                let (origin, at) = placed(&click_ui, frame.origin, frame.at, frame.gui_size);
                press(&click_ui, host, origin, at, frame.gui_size, right)
            }),
    )
}

fn translator(host: &dyn ClientHost) -> impl Fn(&str) -> Option<String> + '_ {
    move |key| host.translate(key)
}

/// Composes the current frame (the font is the draw context's, the language the client's).
fn frame_of(ui: &mut Ui, host: &dyn ClientHost, measure: &dyn Fn(&str) -> f32, pointer: [f32; 2], now: u64) -> Frame {
    if ui.pressed.is_some_and(|(_, t)| now.saturating_sub(t) > PRESS_MS) {
        ui.pressed = None;
    }
    let tr = translator(host);
    let env = Env { measure, tr: &tr, pointer, pressed: ui.pressed.map(|p| p.0) };
    let frame = if let Body::BuildPalette(palette) = &ui.view.body {
        compose::build_palette::compose_with_hover(palette, ui.view.hidden_tabs, ui.scroll, ui.viewport, &env, &mut ui.hover)
    } else if matches!(ui.view.body, Body::Research(_)) {
        let search = Search { query: &ui.research_query, focused: ui.search_focused, current: ui.research_match.as_deref() };
        compose::compose_research_searched(&ui.view, ui.scroll, ui.research_viewport, ui.viewport, search, &env)
    } else if matches!(ui.view.body, Body::Stock(_)) {
        let filter = StockFilter { query: &ui.stock_query, sort: ui.stock_sort, focused: ui.search_focused };
        compose::compose_stock_sized(&ui.view, ui.scroll, filter, ui.viewport, &env)
    } else {
        compose::compose_at_sized(&ui.view, ui.scroll, COLUMN.load(Ordering::Relaxed), ui.viewport, &env)
    };
    ui.scroll = frame.scroll;
    ui.list = frame.list.clone();
    ui.pan = frame.pan;
    frame
}

fn draw(ui: &Arc<Mutex<Ui>>, host: &dyn ClientHost, origin: [f32; 2], at: [f32; 2], pointer: [i32; 2], gui_size: [i32; 2], ctx: &mut dyn DrawContext) {
    let Ok(mut ui) = ui.lock() else { return };
    resize_viewport(&mut ui, gui_size.map(|v| v as f32));
    let palette = matches!(ui.view.body, Body::BuildPalette(_) | Body::Research(_));
    let at = pointer_at(palette, origin, at);
    let frame = {
        let measure = |s: &str| ctx.text_width(s);
        frame_of(&mut ui, host, &measure, at, host.millis())
    };
    let [ox, oy] = if palette { [0.0, 0.0] } else { origin };
    for cmd in &frame.cmds {
        match cmd {
            Cmd::Sprite { tex, dst } => {
                let [w, h] = texture_size(tex).unwrap_or([dst[2], dst[3]]);
                ctx.sprite(&format!("{SPRITE_DIR}{tex}"), [0.0, 0.0, w, h], [dst[0] + ox, dst[1] + oy, dst[2], dst[3]], None);
            }
            Cmd::Fill { rect, argb } => ctx.fill([rect[0] + ox, rect[1] + oy, rect[2], rect[3]], *argb),
            Cmd::Text { text, at, argb, shadow, scale } => ctx.text_scaled(text, [at[0] + ox, at[1] + oy], *scale, *argb, *shadow),
            Cmd::Item { item, at, size } => {
                let pos = [at[0] + ox, at[1] + oy];
                if let Some(&(_, stand_in)) = MODEL_ICONS.iter().find(|(model, _)| *model == item.as_str()) {
                    if let Some(key) = Identifier::parse(stand_in).ok().and_then(|id| host.item_key(&id)) {
                        if ctx.item_model(key, item, pos, *size) { continue; }
                        ctx.item(key, pos, *size);
                        continue;
                    }
                }
                // An item the client doesn't know leaves its place empty.
                if let Some(key) = Identifier::parse(item).ok().and_then(|id| host.item_key(&id)) {
                    ctx.item(key, pos, *size);
                }
            }
            Cmd::Tooltip(lines) => {
                let lines: Vec<Text> = lines.iter().map(|l| Text::literal(l.clone())).collect();
                let _ = ctx.gui_tooltip(&lines, [pointer[0] as f32, pointer[1] as f32]);
            }
            Cmd::Slanted { text, end, argb } => slanted(ctx, text, [end[0] + ox, end[1] + oy], *argb),
        }
    }
}

fn slanted(ctx: &mut dyn DrawContext, text: &str, end: [f32; 2], argb: u32) {
    let width = ctx.text_width(text);
    let text = Text::literal(text.to_owned());
    let pose = [PoseOp::Translate(end[0], end[1]), PoseOp::Rotate(std::f32::consts::FRAC_PI_4)];
    if let Err(e) = ctx.draw_gui(&mut |canvas| canvas.scope(&pose, None, &mut |canvas| canvas.text(&text, [-width, -4.0], argb, false))) {
        log::warn!("foundry: slanted text wasn't drawn: {e:?}");
    }
}

/// The id a press sends; a cargo button keeps its own bit so a mouse button never swaps Drop and Hand over.
fn sent_id(id: crate::core::ui::ids::Id, right: bool) -> crate::core::ui::ids::Id {
    if id.act == crate::core::ui::ids::Act::CargoOffer { return id; }
    id.with_right(right || id.right)
}

/// A press: a button goes to the server (its id carries the scroll); an arrow or the track scrolls here.
fn press(ui: &Arc<Mutex<Ui>>, host: &dyn ClientHost, origin: [f32; 2], at: [f32; 2], gui_size: [i32; 2], right: bool) -> Option<i32> {
    let mut ui = ui.lock().ok()?;
    let Ui { view, paint, .. } = &mut *ui;
    drop_paint(&mut view.body, paint);
    resize_viewport(&mut ui, gui_size.map(|v| v as f32));
    let at = pointer_at(matches!(ui.view.body, Body::BuildPalette(_) | Body::Research(_)), origin, at);
    ui.research_drag_allowed = !right && matches!(ui.view.body, Body::Research(_)) && research_map_contains(&ui, at);
    let measure = |s: &str| host.text_width(&Text::literal(s)) as f32;
    let frame = frame_of(&mut ui, host, &measure, at, host.millis());
    let Some(hit) = frame.hit_at(at).cloned() else {
        ui.search_focused = false;
        return None;
    };
    if !hit.enabled {
        ui.search_focused = false;
        return None;
    }
    if !matches!(hit.target, Target::StockSearch | Target::ResearchSearch) {
        ui.search_focused = false;
    }
    match hit.target {
        Target::Send(mut id) => {
            if id.act == crate::core::ui::ids::Act::ResearchSelect && host.modifiers().shift() {
                id.act = crate::core::ui::ids::Act::ResearchQueue;
            }
            if id.act == crate::core::ui::ids::Act::ScheduleCell && !right && begin_paint(&mut ui, at) {
                return None;
            }
            ui.pressed = Some((id.encode(), host.millis()));
            ui.research_redraw_pending = matches!(ui.view.body, Body::Research(_));
            Some(sent_id(id, right).encode())
        }
        Target::Scroll(rows) => {
            if let Some(list) = &frame.list {
                ui.scroll = list.geom.scrolled(ui.scroll, rows);
            }
            None
        }
        Target::Info => None,
        Target::Pan(delta) => {
            if let Some(pan) = frame.pan {
                COLUMN.store(pan.moved(delta), Ordering::Relaxed);
            }
            None
        }
        Target::Track => {
            if let Some(list) = &frame.list {
                let page = list.geom.track_page(list.track, at, ui.scroll);
                ui.scroll = list.geom.scrolled(ui.scroll, page);
            }
            None
        }
        Target::StockSearch | Target::ResearchSearch => {
            ui.search_focused = true;
            None
        }
        Target::StockClear => {
            ui.stock_query.clear();
            ui.scroll = 0;
            None
        }
        Target::ResearchJumpRunning => {
            let branch = match &ui.view.body {
                Body::Research(r) => r.graph.nodes.iter().find(|n| matches!(n.state, crate::core::ui::research::NodeState::Running(_))).map(|n| n.card.branch),
                _ => None,
            };
            let Some(branch) = branch else { return None };
            if matches!(&ui.view.body, Body::Research(r) if r.branch != branch) {
                ui.research_redraw_pending = true;
                ui.research_jump_branch = Some(branch);
                return Some(Id::new(crate::core::ui::ids::Act::ResearchTab, u16::from(branch)).with_scroll(ui.scroll as u16).encode());
            }
            let bounds = compose::research_map_bounds(ui.viewport);
            let Ui { view, research_viewport, .. } = &mut *ui;
            if let Body::Research(r) = &mut view.body {
                if research_viewport.center_running(r, bounds) { r.detail = None; r.selected = None; }
            }
            None
        }
        Target::ResearchCloseNote => {
            if let Body::Research(r) = &mut ui.view.body { r.detail = None; r.selected = None; }
            None
        }
        Target::StockSort => {
            ui.stock_sort = match ui.stock_sort {
                StockSort::Count => StockSort::Name,
                StockSort::Name => StockSort::Count,
            };
            ui.scroll = 0;
            None
        }
    }
}

/// The wheel scrolls the list, or the sideways columns when it turns sideways or is off the list.
pub fn wheel(event: &ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) {
        return Flow::Continue;
    }
    let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(ui) = active {
        if let Ok(mut ui) = ui.lock() {
            let at = if matches!(ui.view.body, Body::BuildPalette(_) | Body::Research(_)) { event.screen.mouse } else { [event.screen.mouse[0] - event.screen.rect[0], event.screen.mouse[1] - event.screen.rect[1]] };
            let [across, down] = [event.scroll[0], event.scroll[1]];
            let palette = matches!(ui.view.body, Body::BuildPalette(_));
            if matches!(ui.view.body, Body::Research(_)) && research_map_contains(&ui, at) && down != 0.0 {
                ui.research_viewport.zoom_at(at, 1.1_f32.powf(down as f32));
                return Flow::Cancel;
            }
            if palette && across == 0.0 && ui.hover.contains(at) {
                ui.hover.scroll(wheel_rows(down));
                return Flow::Cancel;
            }
            match (ui.list.as_ref().filter(|l| across == 0.0 && ((!palette && ui.pan.is_none()) || inside(l.geom.rect, at))), ui.pan) {
                (Some(list), _) => {
                    let next = list.geom.scrolled(ui.scroll, wheel_rows(down));
                    ui.scroll = next;
                }
                (None, Some(pan)) => COLUMN.store(pan.moved(wheel_rows(if across == 0.0 { down } else { across })), Ordering::Relaxed),
                (None, None) => {}
            }
        }
    }
    Flow::Cancel
}

pub fn drag(event: &ScreenMouseDraggedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) || event.button != 0 { return Flow::Continue; }
    let Some(active) = ACTIVE.lock().ok().and_then(|active| active.clone()) else { return Flow::Continue };
    let Ok(mut ui) = active.lock() else { return Flow::Continue };
    let at = event.screen.mouse;
    if ui.paint.is_some() {
        drag_paint(&mut ui, at[0] - event.screen.rect[0]);
        return Flow::Cancel;
    }
    if !matches!(ui.view.body, Body::Research(_)) { return Flow::Continue; }
    let bounds = compose::research_map_bounds(ui.viewport);
    if ui.research_drag_allowed && research_map_contains(&ui, at) && research_drag(&mut ui.research_viewport, bounds, at, event.delta) { Flow::Cancel } else { Flow::Continue }
}

/// Takes up the brush over the hour at `at`; false without a brush.
fn begin_paint(ui: &mut Ui, at: [f32; 2]) -> bool {
    let scroll = ui.scroll;
    let Body::Schedule(s) = &mut ui.view.body else { return false };
    if s.brush.is_none() { return false; }
    let Some((row, hour)) = compose::schedule::hour_at(s, at, scroll, None) else { return false };
    let Some(before) = s.rows.get(row).map(|r| r.plan) else { return false };
    let paint = Paint { row, scroll, from: hour, to: hour, before };
    paint.show(s);
    ui.paint = Some(paint);
    true
}

fn drag_paint(ui: &mut Ui, x: f32) {
    let scroll = ui.scroll;
    let (Body::Schedule(s), Some(paint)) = (&mut ui.view.body, &mut ui.paint) else { return };
    if let Some((_, hour)) = compose::schedule::hour_at(s, [x, 0.0], scroll, Some(paint.row)) {
        paint.to = hour;
        paint.show(s);
    }
}

/// Forgets a stroke whose release never came, and shows the row as it was.
fn drop_paint(body: &mut Body, paint: &mut Option<Paint>) {
    if let (Some(paint), Body::Schedule(s)) = (paint.take(), body)
        && let Some(row) = s.rows.get_mut(paint.row)
    {
        row.plan = paint.before;
    }
}

/// The button that sends a finished stroke.
fn end_paint(ui: &mut Ui) -> Option<Id> {
    let paint = ui.paint.take()?;
    let row = span_row(paint.row - paint.scroll, paint.from, paint.to);
    Some(Id::new(crate::core::ui::ids::Act::ScheduleFill, row).with_scroll(paint.scroll as u16))
}

/// The mouse button went up: a brush stroke goes to the server.
pub fn released(host: &mut dyn ClientHost, event: &ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) || event.button != 0 { return Flow::Continue; }
    let Some(active) = ACTIVE.lock().ok().and_then(|active| active.clone()) else { return Flow::Continue };
    let id = active.lock().ok().and_then(|mut ui| end_paint(&mut ui));
    if let (Some(id), Some(menu)) = (id, host.local_player().and_then(|player| player.container_menu(&*host))) {
        menu.click_button(host, id.encode());
    }
    Flow::Continue
}

fn research_map_contains(ui: &Ui, at: [f32; 2]) -> bool {
    inside(compose::research_map_bounds(ui.viewport), at)
        && !matches!(&ui.view.body, Body::Research(r) if r.detail.is_some() && inside(compose::research_note_bounds(ui.viewport), at))
}

fn resize_viewport(ui: &mut Ui, size: [f32; 2]) {
    if let Body::Research(research) = &ui.view.body {
        let bounds = compose::research_map_bounds(size);
        if !ui.research_initialized {
            ui.research_viewport.pan = [bounds[0] + 4.0, bounds[1] + 26.0];
            let mut focus = bounds;
            if research.detail.is_some() { focus[2] -= compose::research_note_bounds(size)[2]; }
            ui.research_viewport.center_running(research, focus);
            ui.research_initialized = true;
        } else if ui.viewport != size {
            let old = compose::research_map_bounds(ui.viewport);
            ui.research_viewport.drag([(bounds[2] - old[2]) / 2.0, (bounds[3] - old[3]) / 2.0]);
        }
    }
    ui.viewport = size;
    if ui.research_match_pending && center_match(ui) { ui.research_match_pending = false; }
}

/// Moves the map to Enter's topic, if the shown branch has it.
fn center_match(ui: &mut Ui) -> bool {
    let Body::Research(r) = &ui.view.body else { return false };
    let Some(node) = r.graph.nodes.iter().find(|n| Some(n.id.as_str()) == ui.research_match.as_deref()) else { return false };
    if node.card.branch != r.branch { return false; }
    let mut focus = compose::research_map_bounds(ui.viewport);
    if r.detail.is_some() { focus[2] -= compose::research_note_bounds(ui.viewport)[2]; }
    ui.research_viewport.center_on(focus, node.card.column, node.card.row);
    true
}

/// Enter in the research search: the next match, switching branch through the server when it is elsewhere.
fn jump_to_match(ui: &mut Ui, host: &mut dyn ClientHost) {
    let Body::Research(r) = &ui.view.body else { return };
    let found = research_search::matches(&r.graph, &ui.research_query, &translator(&*host));
    let Some(at) = research_search::next(&r.graph, &found, ui.research_match.as_deref()) else { return };
    let node = &r.graph.nodes[at];
    let (branch, shown) = (node.card.branch, r.branch);
    ui.research_match = Some(node.id.clone());
    if branch == shown {
        center_match(ui);
        return;
    }
    ui.research_match_pending = true;
    ui.research_redraw_pending = true;
    let button = Id::new(crate::core::ui::ids::Act::ResearchTab, u16::from(branch)).with_scroll(ui.scroll as u16).encode();
    if let Some(menu) = host.local_player().and_then(|player| player.container_menu(&*host)) {
        menu.click_button(host, button);
    }
}

fn research_key(ui: &mut Ui, host: &mut dyn ClientHost, key: &str) -> Flow {
    match key {
        "key.keyboard.backspace" => {
            ui.research_query.pop();
            ui.research_match = None;
        }
        "key.keyboard.escape" => {
            ui.research_query.clear();
            ui.research_match = None;
            ui.search_focused = false;
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => jump_to_match(ui, host),
        _ => {}
    }
    Flow::Cancel
}

fn research_drag(viewport: &mut compose::research_map::Viewport, bounds: [f32; 4], at: [f32; 2], delta: [f32; 2]) -> bool {
    let previous = [at[0] - delta[0], at[1] - delta[1]];
    if !inside(bounds, at) || !inside(bounds, previous) { return false; }
    viewport.drag(delta);
    true
}

pub fn key_pressed(host: &mut dyn ClientHost, event: &ScreenKeyPressedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) {
        return Flow::Continue;
    }
    let Some(active) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return Flow::Continue;
    };
    let Ok(mut ui) = active.lock() else {
        return Flow::Continue;
    };
    if matches!(ui.view.body, Body::Research(_)) && ui.search_focused {
        return research_key(&mut ui, host, event.key);
    }
    if !matches!(ui.view.body, Body::Stock(_)) || !ui.search_focused {
        return Flow::Continue;
    }
    match event.key {
        "key.keyboard.backspace" => {
            ui.stock_query.pop();
            ui.scroll = 0;
            Flow::Cancel
        }
        "key.keyboard.escape" => {
            if !ui.stock_query.is_empty() {
                ui.stock_query.clear();
                ui.scroll = 0;
            }
            ui.search_focused = false;
            Flow::Cancel
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
            ui.search_focused = false;
            Flow::Cancel
        }
        _ => Flow::Cancel,
    }
}

pub fn char_typed(event: &ScreenCharTypedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) {
        return Flow::Continue;
    }
    let Some(active) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return Flow::Continue;
    };
    let Ok(mut ui) = active.lock() else {
        return Flow::Continue;
    };
    if matches!(ui.view.body, Body::Research(_)) && ui.search_focused {
        if !event.c.is_control() && ui.research_query.chars().count() < research_search::MAX_QUERY {
            ui.research_query.push(event.c);
            ui.research_match = None;
        }
        return Flow::Cancel;
    }
    if !matches!(ui.view.body, Body::Stock(_)) || !ui.search_focused {
        return Flow::Continue;
    }
    if !event.c.is_control() && ui.stock_query.chars().count() < 48 {
        ui.stock_query.push(event.c);
        ui.scroll = 0;
    }
    Flow::Cancel
}

pub fn register(r: &mut dyn Registrar) {
    r.menu_part(MENU, WindowPart);
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_uses_viewport_coordinates_and_other_windows_remain_local() {
        assert_eq!(pointer_at(true, [80.0, 40.0], [12.5, 30.0]), [92.5, 70.0]);
        assert_eq!(pointer_at(false, [80.0, 40.0], [12.5, 30.0]), [12.5, 30.0]);
    }
    #[test]
    fn right_click_never_swaps_the_cargo_buttons() {
        use crate::core::ui::ids::{Act, Id};
        for own in [false, true] {
            for mouse in [false, true] {
                assert_eq!(sent_id(Id::new(Act::CargoOffer, 7).with_right(own), mouse).right, own);
            }
        }
        assert!(sent_id(Id::new(Act::PaperRow, 7), true).right);
    }
    #[test]
    fn a_press_drops_a_stroke_whose_release_was_lost() {
        use crate::core::schedule::{HourKind, Preset};
        let before = Preset::DayShift.plan();
        let mut s = ScheduleView { picked: None, copying: false, brush: Some(HourKind::Anything), more: 0, rows: vec![crate::core::ui::schedule::ScheduleRow { name: "Ada".into(), plan: before }] };
        let stroke = Paint { row: 0, scroll: 0, from: 9, to: 4, before };
        stroke.show(&mut s);
        assert_ne!(s.rows[0].plan, before);
        let (mut body, mut paint) = (Body::Schedule(s), Some(stroke));
        drop_paint(&mut body, &mut paint);
        assert!(paint.is_none());
        assert!(matches!(&body, Body::Schedule(s) if s.rows[0].plan == before));
    }
    #[test]
    fn research_drag_stays_inside_map() {
        let mut viewport = compose::research_map::Viewport::default();
        assert!(research_drag(&mut viewport, [50.0, 60.0, 150.0, 140.0], [70.0, 80.0], [5.0, 4.0]));
        assert_eq!(viewport.pan, [5.0, 4.0]);
        assert!(!research_drag(&mut viewport, [50.0, 60.0, 150.0, 140.0], [47.0, 80.0], [5.0, 0.0]));
        assert!(!research_drag(&mut viewport, [50.0, 60.0, 150.0, 140.0], [210.0, 80.0], [5.0, 0.0]));
        assert_eq!(viewport.pan, [5.0, 4.0]);
    }

}
