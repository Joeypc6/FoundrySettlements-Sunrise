//! The Colony screen: a client-drawn window in Sunny Lyrics' "Dawn" look (`theme`), with two pages.
//! - **Colonists**: the camp's colonists in a scrollable list (name, job, level, mood, food and rest);
//!   the selected one's card shows needs, mood, skills per work and traits (chips whose tooltip is the
//!   trait's effect).
//! - **Work**: the priority grid, colonists by work types (`Work::ALL`). A click steps a cell
//!   1 → 2 → 3 → 4 → off → 1 and tells the server; a hired colonist's own work stays 1.
//!
//! The server builds a [`HallView`] (`core::hall`) and sends it as JSON; the client keeps the last one,
//! draws it in `screen_render_background` and mounts its buttons in `screen_init_post` on the
//! `foundry_settlements` mod screen, as Sunny Lyrics' panel does. A change goes back as a
//! [`SetPriority`]; the server checks and applies it and sends a fresh view.

use super::state::with_state;
use super::theme;
use super::camp_of;
use crate::core::hall::{self, HallView, SetPriority, Txt};
use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

pub const MOD_ID: &str = "foundry_settlements";
const NET_VIEW: &str = "foundry_settlements:hall";
const NET_SET: &str = "foundry_settlements:hall_set";

static TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    // The view's JSON goes in pieces: a payload string holds at most 4096 bytes.
    let to_client = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET_VIEW.into()), |parts, cx| {
        let json: String = parts.concat();
        let view: HallView = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        received(host, view);
        Ok(())
    });
    let to_server = reg.play_to_server_typed::<String>(PayloadId(NET_SET.into()), |json, cx| {
        let change: SetPriority = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        set_priority(host, player, &change);
        Ok(())
    });
    let _ = TO_CLIENT.set(to_client);
    let _ = TO_SERVER.set(to_server);
}

/// `s` cut into pieces of at most `max` bytes, at character boundaries.
pub fn chunks(s: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let mut cut = rest.len().min(max);
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        out.push(rest[..cut].to_owned());
        rest = &rest[cut..];
    }
    out
}

// ---- Server ------------------------------------------------------------------------------------------------------

fn send(host: &mut dyn ServerHost, player: PlayerRef, view: &HallView) {
    let Some(token) = TO_CLIENT.get() else { return };
    let Ok(json) = ::serde_json::to_string(view) else { return };
    if let Err(e) = token.send(host, player, &chunks(&json, 4000)) {
        log::warn!("foundry: the Colony screen wasn't sent: {e:?}");
    }
}

/// Opens the Colony screen of the player's camp (the nearest one they're admitted to). The town hall
/// block opens it through here too.
pub fn open_hall(host: &mut dyn ServerHost, player: PlayerRef) -> Result<(), Text> {
    let at = player.entity().position(&*host);
    let view = with_state(|s| camp_of(s, player.uuid(), at).map(|i| hall::view(&s.camps[i], true)))
        .ok_or_else(|| crate::tr!("message.foundry_settlements.no_camp", "You have no camp."))?;
    log::info!("foundry: sending the Colony screen ({} colonists)", view.colonists.len());
    send(host, player, &view);
    Ok(())
}

/// Opens the Colony screen on the Huts page at the hut whose block is at `at`.
pub fn open_hut(host: &mut dyn ServerHost, player: PlayerRef, at: [i32; 3]) -> Result<(), Text> {
    let uuid = player.uuid();
    let view = with_state(|s| {
        let i = s.camps.iter().position(|c| c.admits(uuid) && hall::huts(c).iter().any(|h| h.at == at))?;
        let mut v = hall::view(&s.camps[i], true);
        v.focus = Some(at);
        Some(v)
    })
    .ok_or_else(|| crate::tr!("message.foundry_settlements.hut_unknown", "This hut isn't part of your colony; place hut blocks on your colony's land."))?;
    send(host, player, &view);
    Ok(())
}

/// A hut menu action: hire, fire or upgrade; a fresh view of that hut goes back.
fn hut_action(host: &mut dyn ServerHost, player: PlayerRef, op: u8, change: &SetPriority, act: &hall::HutAct) {
    let view = with_state(|s| {
        let camp = hall::find(&mut s.camps, change)?;
        let result = match hall::apply_hut(camp, player.uuid(), op, act) {
            Ok(Some(wp)) => camp.upgrade(wp, None, |st, w, l| super::buildings::styled(&*host, st, w, l)).map(|_| ()),
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        let mut view = hall::view(camp, false);
        view.focus = Some(act.at);
        match result {
            Ok(()) => s.dirty = true,
            Err(why) => view.note = why.into(),
        }
        Some(view)
    });
    if let Some(view) = view {
        send(host, player, &view);
    }
}

/// A change from a player's Work page: checked and applied, then a fresh view goes back (with the
/// reason when it was refused, so the cell shows the camp's real value again).
fn set_priority(host: &mut dyn ServerHost, player: PlayerRef, change: &SetPriority) {
    let op = player.permission_level(&*host).unwrap_or(0);
    if let Some(act) = &change.hut {
        hut_action(host, player, op, change, act);
        return;
    }
    let view = with_state(|s| {
        let camp = hall::find(&mut s.camps, change)?;
        let result = hall::apply(camp, player.uuid(), op, change);
        let mut view = hall::view(camp, false);
        match result {
            Ok(()) => s.dirty = true,
            Err(why) => view.note = why.line().into(),
        }
        Some(view)
    });
    match view {
        Some(view) => send(host, player, &view),
        None => log::debug!("foundry: a priority change for a camp that's gone"),
    }
}

// ---- Client state ------------------------------------------------------------------------------------------------

/// The last view the server sent.
static VIEW: Mutex<Option<HallView>> = Mutex::new(None);
/// Translations of every key the view and the window use, looked up when the view arrives (the draw
/// pass then needs no game calls).
static LANG: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

const COLONISTS: u8 = 0;
const WORK: u8 = 1;
const HUTS: u8 = 2;
/// The selected hut's index on the Huts page.
static SEL_HUT: AtomicUsize = AtomicUsize::new(0);
static HUT_TOP: AtomicUsize = AtomicUsize::new(0);
static PAGE: AtomicU8 = AtomicU8::new(COLONISTS);
/// The selected colonist's id (0: the first).
static SELECTED: AtomicU32 = AtomicU32::new(0);
/// The first row shown on each page.
static LIST_TOP: AtomicUsize = AtomicUsize::new(0);
static GRID_TOP: AtomicUsize = AtomicUsize::new(0);
/// The buttons must be mounted again (a scroll or a selection, done on the next client tick).
static DIRTY: AtomicBool = AtomicBool::new(false);

fn with_view<R>(f: impl FnOnce(&HallView) -> R) -> Option<R> {
    VIEW.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(f)
}

/// Words the window itself uses: (key, English).
const UI: &[(&str, &str)] = &[
    ("screen.foundry_settlements.hall_title", "Foundry Settlements"),
    ("screen.foundry_settlements.hall_colonists", "Colonists"),
    ("screen.foundry_settlements.hall_work", "Work"),
    ("screen.foundry_settlements.hall_count", "%s/%s colonists"),
    ("screen.foundry_settlements.hall_level", "Level %s"),
    ("screen.foundry_settlements.hall_needs", "Needs"),
    ("screen.foundry_settlements.hall_food", "Food"),
    ("screen.foundry_settlements.hall_rest", "Rest"),
    ("screen.foundry_settlements.hall_mood", "Mood"),
    ("screen.foundry_settlements.hall_skills", "Skills"),
    ("screen.foundry_settlements.hall_traits", "Traits"),
    ("screen.foundry_settlements.hall_no_traits", "No traits"),
    ("screen.foundry_settlements.hall_empty", "No colonists yet. Recruit some with /foundry recruit."),
    ("screen.foundry_settlements.hall_hint", "Click a cell: 1 → 2 → 3 → 4 → off. 1 comes first."),
    ("screen.foundry_settlements.doing", "Doing: %s"),
    ("screen.foundry_settlements.hall_huts", "Huts"),
    ("screen.foundry_settlements.hut_level", "Level %s of %s"),
    ("screen.foundry_settlements.hut_unbuilt", "Not built yet"),
    ("screen.foundry_settlements.hut_style", "Style: %s"),
    ("screen.foundry_settlements.hut_workers", "Workers %s/%s"),
    ("screen.foundry_settlements.hut_no_workers", "Nobody works here yet."),
    ("screen.foundry_settlements.hut_hire", "Hire"),
    ("screen.foundry_settlements.hut_no_candidates", "Every colonist has a job."),
    ("screen.foundry_settlements.hut_fire", "Fire"),
    ("screen.foundry_settlements.hut_upgrade", "Upgrade"),
    ("screen.foundry_settlements.hut_none", "No huts yet. Place a hut block on your colony's land."),
    ("screen.foundry_settlements.hall_power_ok", "Power: %s/%s EU/t · Stored %s/%s EU · OK"),
    ("screen.foundry_settlements.hall_power_brownout", "Power: %s/%s EU/t · Stored %s/%s EU · BROWNOUT (%s shed)"),
];

fn collect_keys(t: &Txt, out: &mut Vec<String>) {
    if !t.key.is_empty() {
        out.push(t.key.clone());
    }
    for a in &t.args {
        collect_keys(a, out);
    }
}

fn received(host: &mut dyn ClientHost, view: HallView) {
    log::info!("foundry: Colony screen view received ({} colonists)", view.colonists.len());
    let mut keys: Vec<String> = UI.iter().map(|(k, _)| (*k).to_owned()).collect();
    for w in &view.works {
        collect_keys(&w.title, &mut keys);
        collect_keys(&w.short, &mut keys);
    }
    for c in &view.colonists {
        for t in [&c.role, &c.mood_word, &c.doing] {
            collect_keys(t, &mut keys);
        }
        for chip in &c.traits {
            collect_keys(&chip.name, &mut keys);
        }
    }
    collect_keys(&view.note, &mut keys);
    for h in &view.huts {
        collect_keys(&h.title, &mut keys);
        collect_keys(&h.state, &mut keys);
    }
    let found: HashMap<String, String> = keys.into_iter().filter_map(|k| host.translate(&k).map(|v| (k, v))).collect();
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
    let open = view.open;
    if let Some(at) = view.focus {
        // A hut block (or a hut action): that hut's page.
        PAGE.store(HUTS, Ordering::Relaxed);
        if let Some(i) = view.huts.iter().position(|h| h.at == at) {
            SEL_HUT.store(i, Ordering::Relaxed);
        }
    } else if open {
        // A command or the town hall: start on the first page.
        PAGE.store(COLONISTS, Ordering::Relaxed);
    }
    *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(view);
    if open || host.mod_screen() == Some(MOD_ID) {
        remount(host);
    }
}

/// Opens the screen, or rebuilds its buttons when it's open (opening an open mod screen keeps the old
/// widgets, as Sunny Lyrics found, so it closes first).
fn remount(host: &mut dyn ClientHost) {
    if host.mod_screen() == Some(MOD_ID) {
        host.mod_screen_close(MOD_ID);
    }
    host.mod_screen_open(MOD_ID);
}

/// Client tick: remount after a scroll or a selection.
pub fn client_tick(host: &mut dyn ClientHost) {
    if DIRTY.swap(false, Ordering::Relaxed) && host.mod_screen() == Some(MOD_ID) {
        remount(host);
    }
}

/// A language or resource pack change: the next view looks the words up again.
pub fn forget_lang() {
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `t` in the player's language (as looked up when the view arrived).
fn show(t: &Txt) -> String {
    let lang = LANG.lock().unwrap_or_else(|e| e.into_inner());
    t.render(&|k| lang.as_ref().and_then(|l| l.get(k).cloned()))
}

/// One of the window's own words.
fn ui(key: &str, en: &str) -> String {
    let lang = LANG.lock().unwrap_or_else(|e| e.into_inner());
    lang.as_ref().and_then(|l| l.get(key).cloned()).unwrap_or_else(|| en.to_owned())
}

fn ui_with(key: &str, en: &str, args: &[String]) -> String {
    let mut s = ui(key, en);
    for a in args {
        if let Some(at) = s.find("%s") {
            s.replace_range(at..at + 2, a);
        }
    }
    s
}

/// A view line as game text (buttons and tooltips translate it themselves).
fn text(t: &Txt) -> Text {
    let args: Vec<Text> = t.args.iter().map(text).collect();
    if t.key.is_empty() {
        if args.is_empty() {
            return Text::literal(t.en.clone());
        }
        let mut out = Text::literal(String::new());
        let mut args = args.into_iter();
        let mut rest = t.en.as_str();
        while let Some(at) = rest.find("%s") {
            if at > 0 {
                out = out.append(Text::literal(rest[..at].to_owned()));
            }
            if let Some(a) = args.next() {
                out = out.append(a);
            }
            rest = &rest[at + 2..];
        }
        if !rest.is_empty() {
            out = out.append(Text::literal(rest.to_owned()));
        }
        return out;
    }
    Text::translate_with_fallback(t.key.clone(), t.en.clone(), args)
}

fn tr(key: &str, en: &str) -> Text {
    Text::translate_with_fallback(key, en, Vec::new())
}

// ---- Layout ------------------------------------------------------------------------------------------------------

const WHITE: u32 = 0xFF00_0000 | theme::TEXT;
const SUNNY: u32 = 0xFF00_0000 | theme::ACCENT_HI;
const GREY: u32 = 0xFF00_0000 | theme::MUTED;
const DIM: u32 = 0xFF9C_8C84;
/// Food and rest bars.
const FOOD: u32 = 0xFF00_0000 | theme::ACCENT_HI;
const REST: u32 = 0xFFB8_C4E8;
const TRACK: u32 = 0xFF4E_4445;

const TITLE_H: f32 = 20.0;
const BTN_H: f32 = 20.0;
const TAB_H: f32 = 16.0;
const PAD: f32 = 8.0;
const GAP: f32 = 4.0;
/// Colonists page: list width and row height.
const LIST_W: f32 = 140.0;
const ROW_H: f32 = 22.0;
/// Work page: name column, row height, header height.
const NAME_W: f32 = 76.0;
const GRID_ROW: f32 = 16.0;
const HEAD_H: f32 = 12.0;
const CHIP_H: f32 = 14.0;

pub fn is_ours(screen: &ScreenView<'_>) -> bool {
    screen.id == "mod" && screen.mod_screen == Some(MOD_ID)
}

#[derive(Clone, Copy)]
struct Win {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Win {
    fn cx(&self) -> f32 {
        self.x + PAD
    }
    fn cw(&self) -> f32 {
        self.w - 2.0 * PAD
    }
    /// The page's content top (under the tabs).
    fn top(&self) -> f32 {
        self.y + TITLE_H + 6.0 + TAB_H + 6.0
    }
    fn foot(&self) -> f32 {
        self.y + self.h - BTN_H - PAD
    }
    /// The content's height above the footer.
    fn body(&self) -> f32 {
        self.foot() - 6.0 - self.top()
    }
}

fn window(screen: &ScreenView<'_>) -> Win {
    let [sx, sy, sw, sh] = screen.rect;
    let w = 400.0_f32.min(sw - 8.0).floor();
    let h = 260.0_f32.min(sh - 4.0).floor();
    Win { x: (sx + (sw - w) / 2.0).floor(), y: (sy + ((sh - h) / 2.0).max(2.0)).floor(), w, h }
}

/// The Colonists page's list rect and how many rows fit.
fn list_rect(win: Win) -> ([f32; 4], usize) {
    let r = [win.cx(), win.top(), LIST_W, win.body()];
    (r, ((r[3] / ROW_H).floor() as usize).max(1))
}

/// The Work page's cell width for `n` columns.
fn cell_w(win: Win, n: usize) -> f32 {
    ((win.cw() - NAME_W) / n.max(1) as f32).floor().clamp(10.0, 26.0)
}

fn grid_rows(win: Win) -> usize {
    (((win.body() - HEAD_H - 12.0) / GRID_ROW).floor() as usize).max(1)
}

/// `text` cut with "…" to fit `max` px.
fn fit(d: &dyn DrawContext, text: &str, max: f32) -> String {
    if d.text_width(text) <= max {
        return text.to_owned();
    }
    let mut t = text.to_owned();
    while !t.is_empty() && d.text_width(&format!("{t}…")) > max {
        t.pop();
    }
    format!("{}…", t.trim_end())
}

/// The frame (as Sunny Lyrics' panel): a dark edge, the sunrise sky under warm glass, the accent title
/// bar with the mod's name on the left and the page's on the right.
fn frame(d: &mut dyn DrawContext, win: Win, page: &str) {
    let Win { x, y, w, h } = win;
    d.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], theme::argb(0x1F1A1C, 1.0));
    theme::sky(d, [x, y, w, h], 1.0);
    d.fill([x, y + TITLE_H, w, h - TITLE_H], theme::argb(theme::CARD, 0.9));
    theme::title_bar(d, [x, y, w, TITLE_H]);
    d.text(&ui("screen.foundry_settlements.hall_title", "Foundry Settlements"), [x + PAD, y + 6.0], WHITE, true);
    let tw = d.text_width(page);
    d.text(page, [x + w - PAD - tw, y + 6.0], theme::argb(theme::TEXT2, 1.0), false);
    // The footer's hairline.
    d.fill([x + PAD, win.foot() - 5.0, w - 2.0 * PAD, 1.0], theme::argb(theme::STROKE, 0.18));
}

/// A section heading: small sunny caps over a hairline.
fn heading(d: &mut dyn DrawContext, at: [f32; 2], w: f32, text: &str) {
    d.text_scaled(&text.to_uppercase(), at, 0.75, SUNNY, false);
    d.fill([at[0], at[1] + 8.0, w, 1.0], theme::argb(theme::STROKE, 0.2));
}

fn bar(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], f: f32, colour: u32) {
    d.fill([x, y, w, h], TRACK);
    d.fill([x, y, (w * f.clamp(0.0, 1.0)).round(), h], colour);
}

/// The selected colonist's index in the view.
fn selected(view: &HallView) -> Option<usize> {
    if view.colonists.is_empty() {
        return None;
    }
    let id = SELECTED.load(Ordering::Relaxed);
    Some(view.colonists.iter().position(|c| c.id == id).unwrap_or(0))
}

fn page_name(page: u8) -> String {
    match page {
        WORK => ui("screen.foundry_settlements.hall_work", "Work"),
        HUTS => ui("screen.foundry_settlements.hall_huts", "Huts"),
        _ => ui("screen.foundry_settlements.hall_colonists", "Colonists"),
    }
}

// ---- Mount -------------------------------------------------------------------------------------------------------

fn show_page(host: &mut dyn ClientHost, p: u8) {
    PAGE.store(p, Ordering::Relaxed);
    remount(host);
}

pub fn init(host: &dyn ClientHost, screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    let win = window(screen);
    let page = PAGE.load(Ordering::Relaxed);
    // The tabs.
    let tab_w = 58.0;
    let tabs: [(u8, &str, &str); 3] = [
        (COLONISTS, "screen.foundry_settlements.hall_colonists", "Colonists"),
        (WORK, "screen.foundry_settlements.hall_work", "Work"),
        (HUTS, "screen.foundry_settlements.hall_huts", "Huts"),
    ];
    for (i, (p, k, en)) in tabs.into_iter().enumerate() {
        let r = [win.cx() + i as f32 * (tab_w + GAP), win.y + TITLE_H + 6.0, tab_w, TAB_H];
        // The open page's tab is pressed in (inactive).
        widgets.add_button(Button::new(r, tr(k, en), move |_s: &mut ButtonState, h: &mut dyn ClientHost| show_page(h, p)).active(p != page));
    }
    let done = [win.x + win.w - PAD - 80.0, win.foot(), 80.0, BTN_H];
    widgets.add_button(Button::new(done, tr("gui.done", "Done"), |_s: &mut ButtonState, h: &mut dyn ClientHost| h.mod_screen_close(MOD_ID)));
    let view = VIEW.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(view) = view else { return };
    if page == WORK {
        init_work(win, &view, widgets);
    } else if page == HUTS {
        init_huts(host, win, &view, widgets);
    } else {
        init_colonists(host, win, &view, widgets);
    }
}

/// The selected hut's index in the view.
fn selected_hut(view: &HallView) -> Option<usize> {
    (!view.huts.is_empty()).then(|| SEL_HUT.load(Ordering::Relaxed).min(view.huts.len() - 1))
}

/// The Huts page's card rows: where the workers and the candidates start.
fn hut_rows(card: [f32; 4]) -> (f32, f32) {
    let workers = card[1] + 44.0;
    (workers, workers + 11.0 + 5.0 * (BTN_SMALL + 2.0) + 4.0)
}
const BTN_SMALL: f32 = 13.0;

/// Sends a hut action (the fresh view comes back focused on the hut).
fn hut_act(host: &mut dyn ClientHost, at: [i32; 3], act: &str, colonist: u32) {
    let change = with_view(|v| SetPriority {
        owner: v.owner.clone(),
        camp: v.camp.clone(),
        colonist,
        work: String::new(),
        level: 0,
        hut: Some(hall::HutAct { at, act: act.to_owned(), colonist }),
    });
    let (Some(change), Some(token)) = (change, TO_SERVER.get()) else { return };
    let Ok(json) = ::serde_json::to_string(&change) else { return };
    if let Err(e) = token.send(host, &json) {
        log::warn!("foundry: a hut action wasn't sent: {e:?}");
    }
}

/// The selected hut's buttons: Upgrade, Fire per worker, Hire per candidate.
fn init_huts(host: &dyn ClientHost, win: Win, view: &HallView, widgets: &mut dyn ScreenWidgets) {
    let Some(i) = selected_hut(view) else { return };
    let h = &view.huts[i];
    let card = card_rect(win);
    let at = h.at;
    if h.can_upgrade {
        let label = tr("screen.foundry_settlements.hut_upgrade", "Upgrade");
        let w = host.text_width(&label) as f32 + 12.0;
        widgets.add_button(Button::new([card[0] + card[2] - w, card[1], w, BTN_H - 4.0], label, move |_s: &mut ButtonState, h: &mut dyn ClientHost| hut_act(h, at, "upgrade", 0)));
    }
    let (wy, cy) = hut_rows(card);
    let fire = tr("screen.foundry_settlements.hut_fire", "Fire");
    let fw = host.text_width(&fire) as f32 + 10.0;
    for (k, (id, _)) in h.workers.iter().enumerate().take(5) {
        let id = *id;
        let r = [card[0] + card[2] - fw, wy + 11.0 + k as f32 * (BTN_SMALL + 2.0), fw, BTN_SMALL];
        widgets.add_button(Button::new(r, fire.clone(), move |_s: &mut ButtonState, h: &mut dyn ClientHost| hut_act(h, at, "fire", id)));
    }
    if (h.workers.len() as u32) < h.room {
        let rows = (((win.foot() - 6.0 - (cy + 11.0)) / (BTN_SMALL + 2.0)).floor() as usize).max(1);
        let col = ((card[2] - GAP) / 2.0).floor();
        for (k, (id, name, skill)) in h.candidates.iter().enumerate().take(rows * 2) {
            let id = *id;
            let r = [card[0] + (k % 2) as f32 * (col + GAP), cy + 11.0 + (k / 2) as f32 * (BTN_SMALL + 2.0), col, BTN_SMALL];
            let label = Text::translate_with_fallback("screen.foundry_settlements.hut_hire_one", "Hire %s (%s)", vec![Text::literal(name.clone()), Text::literal(skill.to_string())]);
            widgets.add_button(Button::new(r, label, move |_s: &mut ButtonState, h: &mut dyn ClientHost| hut_act(h, at, "hire", id)));
        }
    }
}

/// The selected colonist's trait chips: small buttons whose tooltip is the trait's effect.
fn init_colonists(host: &dyn ClientHost, win: Win, view: &HallView, widgets: &mut dyn ScreenWidgets) {
    let Some(i) = selected(view) else { return };
    let c = &view.colonists[i];
    let card = card_rect(win);
    let mut x = card[0];
    let mut y = traits_top(card, view.works.len());
    let right = card[0] + card[2];
    for chip in &c.traits {
        let name = text(&chip.name);
        let w = host.text_width(&name) as f32 + 10.0;
        if x + w > right && x > card[0] {
            x = card[0];
            y += CHIP_H + 2.0;
        }
        if y + CHIP_H > win.foot() - 6.0 {
            break;
        }
        let tip = WidgetTooltip::new(text(&chip.desc));
        widgets.add_button(Button::new([x, y, w, CHIP_H], name, |_s: &mut ButtonState, _h: &mut dyn ClientHost| {}).tooltip(tip));
        x += w + GAP;
    }
}

/// The grid's cells: one button per colonist and work.
fn init_work(win: Win, view: &HallView, widgets: &mut dyn ScreenWidgets) {
    let n = view.works.len();
    let cw = cell_w(win, n);
    let rows = grid_rows(win);
    let top = GRID_TOP.load(Ordering::Relaxed).min(view.colonists.len().saturating_sub(rows));
    let y0 = win.top() + HEAD_H;
    for (r, c) in view.colonists.iter().enumerate().skip(top).take(rows) {
        let y = y0 + (r - top) as f32 * GRID_ROW;
        for (k, w) in view.works.iter().enumerate() {
            let rect = [win.cx() + NAME_W + k as f32 * cw, y, cw - 1.0, GRID_ROW - 1.0];
            let level = c.priorities.get(k).copied().unwrap_or(0);
            let skill = c.skills.get(k).copied().unwrap_or(1);
            if c.locked.get(k).copied().unwrap_or(false) {
                let tip = Text::translate_with_fallback("screen.foundry_settlements.hall_locked", "%s: hired, always 1 (skill %s)", vec![text(&w.title), Text::literal(skill.to_string())]);
                widgets.add_button(Button::inactive(rect, Text::literal("1")).tooltip(WidgetTooltip::new(tip)));
                continue;
            }
            let tip = Text::translate_with_fallback("screen.foundry_settlements.hall_cell", "%s (skill %s)", vec![text(&w.title), Text::literal(skill.to_string())]);
            let (colonist, work) = (c.id, w.id.clone());
            let b = Button::new(rect, Text::literal(label(level)), move |s: &mut ButtonState, h: &mut dyn ClientHost| {
                press(h, s, colonist, k, &work);
            });
            widgets.add_button(b.label_text_color(cell_colour(level)).tooltip(WidgetTooltip::new(tip)));
        }
    }
}

fn label(level: u8) -> String {
    if level == 0 { String::new() } else { level.to_string() }
}

/// 1 bright, then fading to 4.
fn cell_colour(level: u8) -> u32 {
    match level {
        1 => SUNNY,
        2 => WHITE,
        3 => 0xFF00_0000 | theme::TEXT2,
        _ => GREY,
    }
}

/// A cell was clicked: step it here at once and tell the server (whose fresh view follows).
fn press(host: &mut dyn ClientHost, s: &mut ButtonState, colonist: u32, k: usize, work: &str) {
    let change = {
        let mut g = VIEW.lock().unwrap_or_else(|e| e.into_inner());
        let Some(view) = g.as_mut() else { return };
        let Some(c) = view.colonists.iter_mut().find(|c| c.id == colonist) else { return };
        let Some(level) = c.priorities.get_mut(k) else { return };
        *level = crate::core::screens::step(*level, false);
        view.note = Txt::default();
        s.message = Text::literal(label(*level));
        s.label_text_color = Some(cell_colour(*level));
        SetPriority { owner: view.owner.clone(), camp: view.camp.clone(), colonist, work: work.to_owned(), level: *level, hut: None }
    };
    let (Some(token), Ok(json)) = (TO_SERVER.get(), ::serde_json::to_string(&change)) else { return };
    if let Err(e) = token.send(host, &json) {
        log::warn!("foundry: a priority change wasn't sent: {e:?}");
    }
}

// ---- Draw --------------------------------------------------------------------------------------------------------

pub fn draw(d: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let win = window(screen);
    let page = PAGE.load(Ordering::Relaxed);
    frame(d, win, &page_name(page));
    let view = VIEW.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(view) = view else { return };
    // The camp's name and size, right of the tabs.
    let count = ui_with("screen.foundry_settlements.hall_count", "%s/%s colonists", &[view.colonists.len().to_string(), view.cap.to_string()]);
    let label = format!("{}  ·  {count}", view.camp);
    let lw = d.text_width(&label);
    d.text(&label, [win.x + win.w - PAD - lw, win.y + TITLE_H + 10.0], GREY, false);
    // The footer: a refusal, else the page's hint or compact Power readout.
    let (note, colour) = if !view.note.is_empty() {
        (show(&view.note), SUNNY)
    } else if page == WORK {
        (ui("screen.foundry_settlements.hall_hint", "Click a cell: 1 → 2 → 3 → 4 → off. 1 comes first."), DIM)
    } else if view.power.has_grid() {
        (show(&hall::power_readout(&view.power)), if view.power.brownout { SUNNY } else { GREY })
    } else {
        (String::new(), DIM)
    };
    d.text(&fit(&*d, &note, win.cw() - 88.0), [win.cx(), win.foot() + 6.0], colour, false);
    if page == HUTS {
        draw_huts(d, win, &view, screen.mouse);
        return;
    }
    if view.colonists.is_empty() {
        d.text(&fit(&*d, &ui("screen.foundry_settlements.hall_empty", "No colonists yet. Recruit some with /foundry recruit."), win.cw()), [win.cx(), win.top() + 4.0], GREY, false);
        return;
    }
    if page == WORK {
        draw_work(d, win, &view, screen.mouse);
    } else {
        draw_colonists(d, win, &view, screen.mouse);
    }
}

fn draw_huts(d: &mut dyn DrawContext, win: Win, view: &HallView, mouse: [f32; 2]) {
    if view.huts.is_empty() {
        d.text(&fit(&*d, &ui("screen.foundry_settlements.hut_none", "No huts yet. Place a hut block on your colony's land."), win.cw()), [win.cx(), win.top() + 4.0], GREY, false);
        return;
    }
    let (list, rows) = list_rect(win);
    let top = HUT_TOP.load(Ordering::Relaxed).min(view.huts.len().saturating_sub(rows));
    let sel = selected_hut(view);
    theme::card(d, list, 0.6);
    for (i, h) in view.huts.iter().enumerate().skip(top).take(rows) {
        let y = list[1] + (i - top) as f32 * ROW_H;
        let row = [list[0] + 1.0, y + 1.0, list[2] - 2.0, ROW_H - 1.0];
        if sel == Some(i) {
            d.fill(row, theme::argb(theme::CARD_RAISED, 1.0));
            d.fill([row[0], row[1], 2.0, row[3]], 0xFF00_0000 | theme::ACCENT);
        } else if inside(row, mouse) {
            d.fill(row, theme::argb(theme::CARD_RAISED, 0.5));
        }
        let lv = if h.level == 0 { "-".to_owned() } else { h.level.to_string() };
        let lvw = d.text_width(&lv);
        d.text(&fit(&*d, &show(&h.title), row[2] - lvw - 14.0), [row[0] + 5.0, y + 3.0], WHITE, true);
        d.text(&lv, [row[0] + row[2] - lvw - 4.0, y + 3.0], SUNNY, false);
        d.text_scaled(&fit(&*d, &show(&h.state), (row[2] - 10.0) / 0.75), [row[0] + 5.0, y + 13.0], 0.75, GREY, false);
    }
    let Some(i) = sel else { return };
    let h = &view.huts[i];
    let card = card_rect(win);
    let [x, y, w, _] = card;
    d.text(&fit(&*d, &show(&h.title), w - 60.0), [x, y], SUNNY, true);
    let level = if h.level == 0 {
        ui("screen.foundry_settlements.hut_unbuilt", "Not built yet")
    } else {
        ui_with("screen.foundry_settlements.hut_level", "Level %s of %s", &[h.level.to_string(), h.max.to_string()])
    };
    d.text(&fit(&*d, &format!("{level} · {}", show(&h.state)), w), [x, y + 12.0], WHITE, false);
    let mut sub = format!("{} {} {}", h.at[0], h.at[1], h.at[2]);
    if !h.style.is_empty() {
        sub = format!("{}  ·  {sub}", ui_with("screen.foundry_settlements.hut_style", "Style: %s", &[h.style.clone()]));
    }
    d.text_scaled(&fit(&*d, &sub, w / 0.75), [x, y + 23.0], 0.75, GREY, false);
    if h.room == 0 {
        return;
    }
    let (wy, cy) = hut_rows(card);
    heading(d, [x, wy], w, &ui_with("screen.foundry_settlements.hut_workers", "Workers %s/%s", &[h.workers.len().to_string(), h.room.to_string()]));
    if h.workers.is_empty() {
        d.text_scaled(&ui("screen.foundry_settlements.hut_no_workers", "Nobody works here yet."), [x, wy + 12.0], 0.75, DIM, false);
    }
    for (k, (_, name)) in h.workers.iter().enumerate().take(5) {
        d.text(&fit(&*d, name, w - 50.0), [x, wy + 13.0 + k as f32 * (BTN_SMALL + 2.0)], WHITE, false);
    }
    if (h.workers.len() as u32) < h.room {
        heading(d, [x, cy], w, &ui("screen.foundry_settlements.hut_hire", "Hire"));
        if h.candidates.is_empty() {
            d.text_scaled(&ui("screen.foundry_settlements.hut_no_candidates", "Every colonist has a job."), [x, cy + 12.0], 0.75, DIM, false);
        }
    }
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

fn draw_colonists(d: &mut dyn DrawContext, win: Win, view: &HallView, mouse: [f32; 2]) {
    let (list, rows) = list_rect(win);
    let top = LIST_TOP.load(Ordering::Relaxed).min(view.colonists.len().saturating_sub(rows));
    let sel = selected(view);
    theme::card(d, list, 0.6);
    for (i, c) in view.colonists.iter().enumerate().skip(top).take(rows) {
        let y = list[1] + (i - top) as f32 * ROW_H;
        let row = [list[0] + 1.0, y + 1.0, list[2] - 2.0, ROW_H - 1.0];
        if sel == Some(i) {
            d.fill(row, theme::argb(theme::CARD_RAISED, 1.0));
            d.fill([row[0], row[1], 2.0, row[3]], 0xFF00_0000 | theme::ACCENT);
        } else if inside(row, mouse) {
            d.fill(row, theme::argb(theme::CARD_RAISED, 0.5));
        }
        let x = row[0] + 5.0;
        let lv = format!("{}", c.level);
        let lvw = d.text_width(&lv);
        d.text(&fit(&*d, &c.name, row[2] - lvw - 14.0), [x, y + 3.0], WHITE, true);
        d.text(&lv, [row[0] + row[2] - lvw - 4.0, y + 3.0], SUNNY, false);
        let sub = format!("{} · {}", show(&c.role), show(&c.mood_word));
        let bars_w = 26.0;
        let sub_max = (row[2] - bars_w - 14.0) / 0.75;
        d.text_scaled(&fit(&*d, &sub, sub_max), [x, y + 13.0], 0.75, GREY, false);
        let bx = row[0] + row[2] - bars_w - 4.0;
        bar(d, [bx, y + 13.0, bars_w, 2.0], c.food, FOOD);
        bar(d, [bx, y + 17.0, bars_w, 2.0], c.rest, REST);
    }
    // A scroll bar when the list is longer than the window.
    if view.colonists.len() > rows {
        let track = [list[0] + list[2] + 1.0, list[1], 2.0, list[3]];
        d.fill(track, theme::argb(theme::STROKE, 0.12));
        let frac = rows as f32 / view.colonists.len() as f32;
        let h = (track[3] * frac).max(8.0);
        let y = track[1] + (track[3] - h) * top as f32 / (view.colonists.len() - rows) as f32;
        d.fill([track[0], y, 2.0, h], SUNNY);
    }
    if let Some(i) = sel {
        draw_card(d, win, view, i);
    }
}

/// The card right of the list.
fn card_rect(win: Win) -> [f32; 4] {
    let x = win.cx() + LIST_W + 10.0;
    [x, win.top(), win.cx() + win.cw() - x, win.body()]
}

/// Skills: three columns of "Name 3".
const SKILL_COLS: usize = 3;
const SKILL_ROW: f32 = 9.0;
/// The row of body lines (pain, consciousness) between the needs and the skills.
const BODY_ROW: f32 = 9.0;

fn skills_top(card: [f32; 4]) -> f32 {
    card[1] + 54.0 + BODY_ROW
}

fn traits_top(card: [f32; 4], works: usize) -> f32 {
    skills_top(card) + 11.0 + works.div_ceil(SKILL_COLS) as f32 * SKILL_ROW + 4.0 + 11.0
}

fn draw_card(d: &mut dyn DrawContext, win: Win, view: &HallView, i: usize) {
    let c = &view.colonists[i];
    let card = card_rect(win);
    let [x, y, w, _] = card;
    // Name, level and job.
    d.text(&fit(&*d, &c.name, w), [x, y], SUNNY, true);
    let level = ui_with("screen.foundry_settlements.hall_level", "Level %s", &[c.level.to_string()]);
    d.text(&fit(&*d, &format!("{level} · {}", show(&c.role)), w), [x, y + 10.0], WHITE, false);
    d.text_scaled(&fit(&*d, &show(&c.doing), w / 0.75), [x, y + 20.0], 0.75, GREY, false);
    // Needs and mood, side by side.
    let half = ((w - 8.0) / 2.0).floor();
    let ny = y + 30.0;
    heading(d, [x, ny], half, &ui("screen.foundry_settlements.hall_needs", "Needs"));
    let need = |d: &mut dyn DrawContext, row: f32, name: &str, f: f32, colour: u32| {
        let yy = ny + 11.0 + row * 7.0;
        d.text_scaled(name, [x, yy - 1.0], 0.75, GREY, false);
        let pct = format!("{:.0}%", f * 100.0);
        let pw = d.text_width(&pct) * 0.75;
        bar(d, [x + 30.0, yy + 1.0, half - 34.0 - pw, 3.0], f, colour);
        d.text_scaled(&pct, [x + half - pw, yy - 1.0], 0.75, GREY, false);
    };
    need(d, 0.0, &ui("screen.foundry_settlements.hall_food", "Food"), c.food, FOOD);
    need(d, 1.0, &ui("screen.foundry_settlements.hall_rest", "Rest"), c.rest, REST);
    let mx = x + half + 8.0;
    heading(d, [mx, ny], half, &ui("screen.foundry_settlements.hall_mood", "Mood"));
    let mood = show(&c.mood_word);
    d.text(&mood, [mx, ny + 11.0], WHITE, false);
    let score = format!("{:+}", c.mood);
    let sx = mx + d.text_width(&mood) + 4.0;
    d.text_scaled(&score, [sx, ny + 12.0], 0.75, GREY, false);
    // The mood on a -100..100 line, centre marked.
    let my = ny + 21.0;
    d.fill([mx, my, half, 2.0], TRACK);
    d.fill([mx + half / 2.0, my - 1.0, 1.0, 4.0], theme::argb(theme::STROKE, 0.5));
    let at = mx + half * ((c.mood as f32 + 100.0) / 200.0).clamp(0.0, 1.0);
    d.fill([at - 1.0, my - 1.0, 3.0, 4.0], SUNNY);
    // The body: pain and consciousness, only while hurt.
    if !c.body.is_empty() {
        let line = c.body.iter().map(show).collect::<Vec<_>>().join(" · ");
        d.text_scaled(&fit(&*d, &line, w / 0.75), [x, y + 54.0], 0.75, 0xFFE0_5050, false);
    }
    // Skills per work.
    let sy = skills_top(card);
    heading(d, [x, sy], w, &ui("screen.foundry_settlements.hall_skills", "Skills"));
    let col = (w / SKILL_COLS as f32).floor();
    for (k, work) in view.works.iter().enumerate() {
        let (cx, cy) = (x + (k % SKILL_COLS) as f32 * col, sy + 11.0 + (k / SKILL_COLS) as f32 * SKILL_ROW);
        let skill = c.skills.get(k).copied().unwrap_or(1);
        let n = skill.to_string();
        let nw = d.text_width(&n) * 0.75;
        d.text_scaled(&fit(&*d, &show(&work.title), (col - nw - 8.0) / 0.75), [cx, cy], 0.75, GREY, false);
        let colour = if skill >= 5 { SUNNY } else { WHITE };
        d.text_scaled(&n, [cx + col - nw - 6.0, cy], 0.75, colour, false);
    }
    // Traits: the chips are buttons (mounted in `init`); only the heading here.
    let ty = traits_top(card, view.works.len()) - 11.0;
    heading(d, [x, ty], w, &ui("screen.foundry_settlements.hall_traits", "Traits"));
    if c.traits.is_empty() {
        d.text_scaled(&ui("screen.foundry_settlements.hall_no_traits", "No traits"), [x, ty + 11.0], 0.75, DIM, false);
    }
}

fn draw_work(d: &mut dyn DrawContext, win: Win, view: &HallView, mouse: [f32; 2]) {
    let n = view.works.len();
    let cw = cell_w(win, n);
    let rows = grid_rows(win);
    let top = GRID_TOP.load(Ordering::Relaxed).min(view.colonists.len().saturating_sub(rows));
    let x0 = win.cx() + NAME_W;
    let y0 = win.top() + HEAD_H;
    // Column headers: the works' short names, the hovered column lit.
    let hovered = (mouse[0] >= x0 && mouse[1] >= win.top() && mouse[1] < y0 + rows as f32 * GRID_ROW).then(|| ((mouse[0] - x0) / cw) as usize).filter(|k| *k < n);
    for (k, w) in view.works.iter().enumerate() {
        let s = fit(&*d, &show(&w.short), (cw - 1.0) / 0.75);
        let sw = d.text_width(&s) * 0.75;
        let colour = if hovered == Some(k) { SUNNY } else { GREY };
        d.text_scaled(&s, [x0 + k as f32 * cw + ((cw - sw) / 2.0).max(0.0), win.top() + 2.0], 0.75, colour, false);
    }
    d.fill([win.cx(), y0 - 2.0, win.cw(), 1.0], theme::argb(theme::STROKE, 0.2));
    // The hovered column's full title, under the grid.
    if let Some(k) = hovered {
        let t = show(&view.works[k].title);
        d.text_scaled(&t, [x0, y0 + rows.min(view.colonists.len()) as f32 * GRID_ROW + 3.0], 0.75, SUNNY, false);
    }
    for (r, c) in view.colonists.iter().enumerate().skip(top).take(rows) {
        let y = y0 + (r - top) as f32 * GRID_ROW;
        if (r - top) % 2 == 1 {
            d.fill([win.cx(), y, win.cw(), GRID_ROW - 1.0], theme::argb(theme::CARD_RAISED, 0.45));
        }
        d.text(&fit(&*d, &c.name, NAME_W - 6.0), [win.cx() + 2.0, y + 4.0], WHITE, false);
    }
    if view.colonists.len() > rows {
        let track = [win.cx() + win.cw() + 2.0, y0, 2.0, rows as f32 * GRID_ROW];
        d.fill(track, theme::argb(theme::STROKE, 0.12));
        let h = (track[3] * rows as f32 / view.colonists.len() as f32).max(8.0);
        let y = track[1] + (track[3] - h) * top as f32 / (view.colonists.len() - rows) as f32;
        d.fill([track[0], y, 2.0, h], SUNNY);
    }
}

// ---- Input -------------------------------------------------------------------------------------------------------

/// A left click on the Colonists list selects that colonist. `true` when it was ours.
pub fn mouse_pressed(screen: &ScreenView<'_>) -> bool {
    let page = PAGE.load(Ordering::Relaxed);
    let win = window(screen);
    if page == HUTS {
        let (list, rows) = list_rect(win);
        if !inside(list, screen.mouse) {
            return false;
        }
        let Some(Some(i)) = with_view(|v| {
            let top = HUT_TOP.load(Ordering::Relaxed).min(v.huts.len().saturating_sub(rows));
            let i = top + ((screen.mouse[1] - list[1]) / ROW_H) as usize;
            (i < v.huts.len()).then_some(i)
        }) else {
            return false;
        };
        SEL_HUT.store(i, Ordering::Relaxed);
        DIRTY.store(true, Ordering::Relaxed);
        return true;
    }
    if page != COLONISTS {
        return false;
    }
    let (list, rows) = list_rect(win);
    if !inside(list, screen.mouse) {
        return false;
    }
    let Some(id) = with_view(|v| {
        let top = LIST_TOP.load(Ordering::Relaxed).min(v.colonists.len().saturating_sub(rows));
        let i = top + ((screen.mouse[1] - list[1]) / ROW_H) as usize;
        v.colonists.get(i).map(|c| c.id)
    })
    .flatten() else {
        return false;
    };
    SELECTED.store(id, Ordering::Relaxed);
    DIRTY.store(true, Ordering::Relaxed);
    true
}

/// The wheel scrolls the Colonists list or the Work grid. `true` when it moved.
pub fn scrolled(screen: &ScreenView<'_>, dy: f64) -> bool {
    let win = window(screen);
    let page = PAGE.load(Ordering::Relaxed);
    let Some(len) = with_view(|v| if page == HUTS { v.huts.len() } else { v.colonists.len() }) else { return false };
    let (slot, rows) = if page == HUTS {
        let (list, rows) = list_rect(win);
        if !inside(list, screen.mouse) {
            return false;
        }
        (&HUT_TOP, rows)
    } else if page == WORK {
        (&GRID_TOP, grid_rows(win))
    } else {
        let (list, rows) = list_rect(win);
        if !inside(list, screen.mouse) {
            return false;
        }
        (&LIST_TOP, rows)
    };
    let max = len.saturating_sub(rows);
    let old = slot.load(Ordering::Relaxed).min(max);
    let new = if dy > 0.0 { old.saturating_sub(1) } else if dy < 0.0 { (old + 1).min(max) } else { old };
    slot.store(new, Ordering::Relaxed);
    // The grid's cells are buttons; the list is only drawn.
    if new != old && std::ptr::eq(slot, &GRID_TOP) {
        DIRTY.store(true, Ordering::Relaxed);
    }
    true
}
