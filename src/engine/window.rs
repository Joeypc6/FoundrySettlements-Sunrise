//! The drawn windows (every Foundry screen): the client's screen and the server's button Part.
//!
//! - Server: [`open`] sends the [`View`] as the blockless menu's opening bytes; a press comes back as
//!   a button id (`menu_button_valid`, then `menu_button`) which `screens::window_button` resolves
//!   against the targets the server kept, gates by rank and applies. The client decides nothing.
//! - Client: the screen factory decodes the view, keeps the scroll, and each frame runs
//!   `core::ui::compose` and executes its commands on the draw context. The wheel scrolls the list
//!   (`wheel`); a redraw after an action reopens the menu in place with the scroll restored.

use super::screens;
use crate::core::ui::compose::{self, Cmd, Env, Frame, Target};
use crate::core::ui::ids::Id;
use crate::core::ui::layout::{SPRITE_DIR, texture_size};
use crate::core::ui::list::wheel_rows;
use crate::core::ui::view::View;
use mod_api::prelude::*;
use mod_api::*;
use std::sync::{Arc, Mutex, OnceLock};

/// The window's menu type (`data/foundry_settlements/sunrise/menu/window.json`).
pub const MENU: &str = "foundry_settlements:window";
/// How long a pressed button shows pressed (the redraw usually replaces the window sooner).
const PRESS_MS: u64 = 300;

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
}

/// The window open on this client (the wheel hook has no handle on it).
static ACTIVE: Mutex<Option<Arc<Mutex<Ui>>>> = Mutex::new(None);

/// The screen factory: decodes the opening bytes into a view; a bad one declines the opening.
pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let view = View::decode(open.extra)?;
    let [width, height] = compose::size(view.kind());
    let ui = Arc::new(Mutex::new(Ui { scroll: usize::from(view.scroll), view, pressed: None, list: None }));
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
    let (draw_ui, click_ui) = (ui.clone(), ui);
    Some(
        MenuScreen::new(layout)
            .with_draw(move |host, frame, ctx| draw(&draw_ui, host, frame.origin, frame.at, frame.pointer, ctx))
            .with_click(move |host, frame, right| press(&click_ui, host, frame.at, right)),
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
    let frame = compose::compose(&ui.view, ui.scroll, &env);
    ui.scroll = frame.scroll;
    ui.list = frame.list;
    frame
}

fn draw(ui: &Arc<Mutex<Ui>>, host: &dyn ClientHost, origin: [f32; 2], at: [f32; 2], pointer: [i32; 2], ctx: &mut dyn DrawContext) {
    let Ok(mut ui) = ui.lock() else { return };
    let frame = {
        let measure = |s: &str| ctx.text_width(s);
        frame_of(&mut ui, host, &measure, at, host.millis())
    };
    let [ox, oy] = origin;
    for cmd in &frame.cmds {
        match cmd {
            Cmd::Sprite { tex, dst } => {
                let [w, h] = texture_size(tex).unwrap_or([dst[2], dst[3]]);
                ctx.sprite(&format!("{SPRITE_DIR}{tex}"), [0.0, 0.0, w, h], [dst[0] + ox, dst[1] + oy, dst[2], dst[3]], None);
            }
            Cmd::Fill { rect, argb } => ctx.fill([rect[0] + ox, rect[1] + oy, rect[2], rect[3]], *argb),
            Cmd::Text { text, at, argb, shadow } => ctx.text(text, [at[0] + ox, at[1] + oy], *argb, *shadow),
            Cmd::Item { item, at, size } => {
                // An item the client doesn't know leaves its place empty.
                if let Some(key) = Identifier::parse(item).ok().and_then(|id| host.item_key(&id)) {
                    ctx.item(key, [at[0] + ox, at[1] + oy], *size);
                }
            }
            Cmd::Tooltip(lines) => {
                let lines: Vec<Text> = lines.iter().map(|l| Text::literal(l.clone())).collect();
                let _ = ctx.gui_tooltip(&lines, [pointer[0] as f32, pointer[1] as f32]);
            }
        }
    }
}

/// A press: a button goes to the server (its id carries the scroll); an arrow or the track scrolls here.
fn press(ui: &Arc<Mutex<Ui>>, host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<i32> {
    let mut ui = ui.lock().ok()?;
    let measure = |s: &str| host.text_width(&Text::literal(s)) as f32;
    let frame = frame_of(&mut ui, host, &measure, at, host.millis());
    let hit = frame.hit_at(at)?.clone();
    if !hit.enabled {
        return None;
    }
    match hit.target {
        Target::Send(id) => {
            ui.pressed = Some((id.encode(), host.millis()));
            // A button that stands for a right click (sell all, cancel) keeps its bit on a left press.
            Some(id.with_right(right || id.right).encode())
        }
        Target::Scroll(rows) => {
            if let Some(list) = frame.list {
                ui.scroll = list.geom.scrolled(ui.scroll, rows);
            }
            None
        }
        Target::Info => None,
        Target::Track => {
            if let Some(list) = frame.list {
                let page = list.geom.track_page(list.track, at, ui.scroll);
                ui.scroll = list.geom.scrolled(ui.scroll, page);
            }
            None
        }
    }
}

/// The wheel over the window scrolls its list; nothing else reads it then.
pub fn wheel(event: &ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) {
        return Flow::Continue;
    }
    let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(ui) = active {
        if let Ok(mut ui) = ui.lock() {
            if let Some(list) = ui.list {
                ui.scroll = list.geom.scrolled(ui.scroll, wheel_rows(event.scroll[1]));
            }
        }
    }
    Flow::Cancel
}

pub fn register(r: &mut dyn Registrar) {
    r.menu_part(MENU, WindowPart);
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}
