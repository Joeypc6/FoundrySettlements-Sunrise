//! The tutorial's game half: loads the chapters, checks each online player about once a second, remembers what they
//! did and answers the tab and `/foundry tutorial`.

use super::DIMENSION;
use super::screens::CampKey;
use super::state::{State, with_state};
use crate::core::Slot;
use crate::core::camp::{Camp, GUARD_WEAPONS, is_combat_weapon};
use crate::core::permissions::Action as Right;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::traders::Act as Deal;
use crate::core::tutorial::{Action, Book, Deed, FOLDER, Facts, Mods, Needs};
use crate::core::ui::registry::{self, Window};
use crate::core::ui::tutorial::{self as tab, Pressed, TutorialLive};
use crate::{tr, trx};
use mod_api::text::{TextClick, TextStyle};
use mod_api::*;
use std::sync::{Arc, LazyLock, RwLock};

static BOOK: LazyLock<RwLock<Arc<Book>>> = LazyLock::new(Default::default);

const CHECK_TICKS: u64 = 20;

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files = context
            .list()
            .filter_map(|id| {
                let text = std::str::from_utf8(context.read(id)?).ok()?;
                Some((id.to_string(), text.to_owned()))
            })
            .collect();
        let (book, errors) = Book::load(files);
        for error in errors {
            log::warn!("foundry: tutorial chapter {error}");
        }
        Ok(Box::new(move || {
            *BOOK.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(book)
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:tutorial")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the tutorial reload listener");
    }
}

fn book() -> Arc<Book> {
    Arc::clone(&BOOK.read().unwrap_or_else(|e| e.into_inner()))
}

fn mods(host: &dyn Host, book: &Book) -> Mods {
    book.required_mods()
        .into_iter()
        .filter(|id| mod_api::prelude::LevelsHost::is_loaded(host, id))
        .map(str::to_owned)
        .collect()
}

/// What `player`'s tab shows.
pub fn live(host: &dyn Host, state: &State, player: u128) -> TutorialLive {
    let book = book();
    let mods = mods(host, &book);
    let progress = state.tutorial.get(&player).cloned().unwrap_or_default();
    TutorialLive {
        book,
        mods,
        progress,
    }
}

/// The colony a player helps run, the nearest one: its state is what ticks their steps.
fn colony_of(state: &State, player: u128, at: Option<[f64; 3]>) -> Option<usize> {
    state
        .camps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.can(player, Right::ManageHuts))
        .min_by_key(|(_, c)| {
            at.map_or(0, |p| {
                let (dx, dz) = (p[0] - f64::from(c.center[0]), p[2] - f64::from(c.center[2]));
                (dx * dx + dz * dz) as i64
            })
        })
        .map(|(i, _)| i)
}

fn facts<'a>(
    host: &mut dyn ServerHost,
    level: LevelRef,
    camp: Option<&'a Camp>,
    needs: Needs,
) -> Facts<'a> {
    let mut facts = Facts {
        camp,
        ..Default::default()
    };
    let Some(camp) = camp else { return facts };
    if needs.stock {
        for &pos in &camp.rt.stockpiles {
            if !level.is_loaded(&*host, pos) {
                continue;
            }
            let Some(cap) = level.capability(host, &ITEMS, pos, None) else {
                continue;
            };
            for slot in 0..cap.size(host) {
                let n = cap.amount(host, slot);
                if n == 0 {
                    continue;
                }
                let Some(resource) = cap.resource(host, slot) else {
                    continue;
                };
                if let Some(id) = super::state::logical_item_id(&*host, &resource) {
                    *facts.stock.entry(id).or_default() += n;
                }
            }
        }
    }
    if needs.gear {
        let host: &dyn ServerHost = host;
        let guard = Identifier::parse(GUARD_WEAPONS)
            .ok()
            .and_then(|id| host.tags().key(&id));
        for c in camp.colonists.iter().filter(|c| c.prisoner.is_none()) {
            let Some(living) = level
                .entity_by_uuid(host, EntityUuid(c.uuid))
                .and_then(|e| host.living(e))
            else {
                continue;
            };
            let worn = |slot: Slot| {
                living
                    .with_equipment(host, super::world::slot_of(slot), |v| v.project())
                    .flatten()
            };
            if let Some(stack) = worn(Slot::MainHand) {
                let weapon = super::state::logical_item_id(host, &ItemResource::of(&stack))
                    .is_some_and(|id| is_combat_weapon(&id))
                    || guard.is_some_and(|key| {
                        host.tags().is_in_tag(stack.item(), key.typed::<ItemKey>()) == Some(true)
                    });
                facts.armed += u32::from(weapon);
            }
            facts.armoured += u32::from(Slot::ARMOUR.into_iter().any(|slot| worn(slot).is_some()));
        }
    }
    facts
}

fn open_link(label: Text) -> Text {
    let mut style = TextStyle::default();
    style.color = Some("yellow".into());
    style.underlined = Some(true);
    style.click = Some(TextClick::RunCommand("/foundry tutorial".into()));
    label.with_style(style)
}

fn keyed(key: &str) -> Text {
    Text::translate(key.to_owned(), Vec::new())
}

/// Ticks what holds for `player` now; the notice to send them, if any.
fn check(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: &mut State,
    player: u128,
    at: Option<[f64; 3]>,
    book: &Book,
    mods: &Mods,
) -> (bool, Option<Text>) {
    let steps = book.steps(mods);
    let index = colony_of(state, player, at);
    let camp = index.map(|i| &state.camps[i]);
    let progress = state.tutorial.entry(player).or_default();
    if !progress.active(&steps) {
        return (false, None);
    }
    let facts = facts(host, level, camp, progress.needs(&steps));
    let before = progress.shown(&steps);
    if !progress.evaluate(&steps, &facts) {
        return (false, None);
    }
    state.dirty = true;
    let Some(finished) =
        before.filter(|&i| progress.following && progress.done.contains(&steps[i].key))
    else {
        return (true, None);
    };
    let notice = match progress.shown(&steps) {
        Some(next) => trx!(
            "message.foundry_settlements.tutorial_next",
            "Tutorial step done: %s. Next: %s",
            keyed(&steps[finished].step.title_key),
            open_link(keyed(&steps[next].step.title_key))
        ),
        None => open_link(tr!(
            "message.foundry_settlements.tutorial_finished",
            "Tutorial finished."
        )),
    };
    (true, Some(notice))
}

/// Draws the player's open Tutorial tab again.
fn redraw(state: &mut State, player: u128) {
    if let Some(open) = state
        .screens
        .get(&player)
        .filter(|open| tab::is_screen(open.screen))
    {
        let again = (player, open.camp.clone(), open.screen, 0);
        state.redraw.push(again);
    }
}

/// About once a second: every online player's steps.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % CHECK_TICKS != 0 {
        return;
    }
    let book = book();
    if book.chapters.is_empty() {
        return;
    }
    let mods = mods(&*host, &book);
    let mut players = Vec::new();
    for player in host.players().server_players() {
        let at = player
            .body(&*host)
            .and_then(|b| b.entity().position(&*host));
        players.push((player, player.uuid(), at));
    }
    let notices = with_state(|state| {
        let mut notices = Vec::new();
        if !state.loaded || !state.world_loaded {
            return notices;
        }
        for &(player, uuid, at) in &players {
            if !state.tutorial.get(&uuid).is_some_and(|p| p.hinted) {
                state.tutorial.entry(uuid).or_default().hinted = true;
                state.dirty = true;
                notices.push((player, open_link(tr!("message.foundry_settlements.tutorial_hint", "New to Foundry Settlements? Type /foundry tutorial to learn it step by step."))));
            }
            // Who never opened the tutorial costs nothing.
            if !state.tutorial.get(&uuid).is_some_and(|p| p.following) {
                continue;
            }
            let (changed, notice) = check(host, level, state, uuid, at, &book, &mods);
            if changed {
                redraw(state, uuid);
            }
            notices.extend(notice.map(|n| (player, n)));
        }
        notices
    });
    for (player, notice) in notices {
        let _ = player.tell(host, notice);
    }
}

/// Checks one player at once, so a click or an opened window shows what already holds.
fn check_now(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(level) = host.level(DIMENSION) else {
        return;
    };
    let book = book();
    let mods = mods(&*host, &book);
    let uuid = player.uuid();
    let at = player
        .body(&*host)
        .and_then(|b| b.entity().position(&*host));
    let notice = with_state(|state| {
        if state.loaded && state.world_loaded {
            check(host, level, state, uuid, at, &book, &mods).1
        } else {
            None
        }
    });
    if let Some(notice) = notice {
        let _ = player.tell(host, notice);
    }
}

fn note_in(state: &mut State, player: u128, deed: Deed) {
    if state.tutorial.entry(player).or_default().note(deed) {
        state.dirty = true;
    }
}

/// Remembers something `player` did.
pub fn note(player: u128, deed: Deed) {
    with_state(|state| note_in(state, player, deed));
}

/// Before a window is drawn: opening the Tutorial tab starts following it and ticks what already holds.
pub fn opening(host: &mut dyn ServerHost, player: PlayerRef, screen: Screen) {
    if !tab::is_screen(screen) {
        return;
    }
    with_state(|state| {
        let progress = state.tutorial.entry(player.uuid()).or_default();
        if !progress.following {
            progress.following = true;
            state.dirty = true;
        }
    });
    check_now(host, player);
}

/// A window was shown to `player`.
pub fn opened(state: &mut State, player: u128, screen: Screen) {
    // The factions window has no tab in the registry.
    if matches!(screen, Screen::Factions { .. }) {
        note_in(state, player, Deed::Did(Action::ViewFactions));
    }
    let Some(shown) = registry::tab_of_screen(screen) else {
        return;
    };
    let window = match shown.window {
        Window::Colony => Action::OpenColony,
        Window::Build => Action::OpenBuild,
        Window::Hut => Action::OpenHut,
        Window::Body => Action::OpenColonist,
    };
    // The tutorial's own tab is no visit to the colony window.
    if !tab::is_screen(screen) {
        note_in(state, player, Deed::Did(window));
    }
    note_in(state, player, Deed::Tab(shown.id));
}

/// A window button was pressed; only a press the player's rank allows counts.
pub fn clicked(state: &mut State, player: u128, camp_id: &CampKey, click: &Click) {
    let action = match click {
        Click::Priority { .. } => Action::ChangePriority,
        Click::ResearchView { page, .. } if *page > 0 => Action::ViewResearch,
        Click::Trade(
            Deal::Accept | Deal::Buy(_) | Deal::Sell(_) | Deal::Hire(_) | Deal::Captive(_),
        ) => Action::Trade,
        _ => return,
    };
    let allowed = state
        .camps
        .iter()
        .find(|c| c.owner == camp_id.0 && c.name == camp_id.1)
        .is_some_and(|c| {
            c.admits(player) && screens::click_needs(click).is_none_or(|need| c.can(player, need))
        });
    if allowed {
        note_in(state, player, Deed::Did(action));
    }
}

fn guide(host: &mut dyn ServerHost, player: PlayerRef, page: &str) {
    for line in super::guide_pages::page(page) {
        let _ = player.tell(host, line);
    }
    note(player.uuid(), Deed::Guide(page));
}

/// A button of the tab, or the matching command.
pub fn press(host: &mut dyn ServerHost, player: PlayerRef, code: u16, arg: u32) {
    let book = book();
    let mods = mods(&*host, &book);
    let uuid = player.uuid();
    let pressed = with_state(|state| {
        let pressed = tab::press(
            state.tutorial.entry(uuid).or_default(),
            &book,
            &mods,
            code,
            arg,
        );
        if pressed != Pressed::Nothing {
            state.dirty = true;
        }
        pressed
    });
    if let Pressed::Guide(page) = &pressed {
        guide(host, player, page);
    }
    check_now(host, player);
}

/// `/foundry tutorial <what>`: the buttons of the step the player is at.
pub fn command(host: &mut dyn ServerHost, player: PlayerRef, what: &str) -> Result<(), Text> {
    let code = match what {
        "show" => return super::screens::open(host, player, tab::screen()),
        "skip" => tab::SKIP,
        "back" => tab::BACK,
        "stop" => tab::STOP,
        "resume" => tab::RESUME,
        "restart" => tab::RESTART,
        _ => {
            return Err(tr!(
                "message.foundry_settlements.tutorial_usage",
                "Use /foundry tutorial show, skip, back, stop, resume or restart."
            ));
        }
    };
    let book = book();
    let mods = mods(&*host, &book);
    let uuid = player.uuid();
    let shown = |state: &State| {
        let steps = book.steps(&mods);
        let progress = state.tutorial.get(&uuid).cloned().unwrap_or_default();
        let at = progress.shown(&steps);
        (
            progress.stopped,
            at.map(|i| {
                (
                    i as u32,
                    steps[i].step.title_key.clone(),
                    steps[i].step.text_key.clone(),
                )
            }),
        )
    };
    let arg = with_state(|state| shown(state).1.map_or(u32::MAX, |step| step.0));
    press(host, player, code, arg);
    let line = match with_state(|state| shown(state)) {
        (true, _) => tr!(
            "message.foundry_settlements.tutorial_stopped",
            "Tutorial stopped. /foundry tutorial resume goes on."
        ),
        (false, Some((_, title, text))) => trx!(
            "message.foundry_settlements.tutorial_step",
            "Tutorial: %s. %s",
            keyed(&title),
            keyed(&text)
        ),
        (false, None) => tr!(
            "message.foundry_settlements.tutorial_finished",
            "Tutorial finished."
        ),
    };
    let _ = player.tell(host, line);
    with_state(|state| redraw(state, uuid));
    Ok(())
}

/// The window of a player with no colony.
pub fn campless_view(
    host: &dyn Host,
    player: u128,
    scroll: u16,
) -> Option<(crate::core::ui::view::View, crate::core::ui::build::Targets)> {
    let shown = Live {
        tutorial: Some(with_state(|state| live(host, state, player))),
        ..Default::default()
    };
    tab::campless_view(player, &shown, scroll)
}

#[cfg(test)]
#[path = "tutorial_tests.rs"]
mod tutorial_tests;
