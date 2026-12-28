//! The camp's screens: every one is a drawn window (`window.rs`, built by `core::ui`); Foundry opens
//! no chest menu. The server decides everything: a button press is resolved against what the server
//! built, gated by the player's rank, applied, and the next window is drawn on the next tick.

use super::state::{Deferred, State, try_with_state, with_state};
use super::{DIMENSION, camp_of, window, world};
use crate::core::World;
use crate::core::screens::{self, Click, Live, Screen};
use crate::core::ui::{self, build::Targets, ids::Id};
use crate::tr;
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

#[path = "cargo_drop.rs"]
mod cargo_drop;

const ACTIVITY_REFRESH_TICKS: u64 = 40;

static ACTIVITY_CACHE: Mutex<Option<HashMap<u128, (u64, u16, Vec<u8>)>>> = Mutex::new(None);

fn activity_cache<T>(f: impl FnOnce(&mut HashMap<u128, (u64, u16, Vec<u8>)>) -> T) -> T {
    f(ACTIVITY_CACHE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

/// A camp's identity: its leader and name.
pub type CampKey = (u128, String);

// FACTIONS-EVO U1 (begin): sentinel for the campless factions window.
pub(crate) fn no_camp() -> CampKey {
    (0, String::new())
}

fn is_campless(k: &CampKey) -> bool {
    k.0 == 0 && k.1.is_empty()
}
// FACTIONS-EVO U1 (end)

/// What a player's open Foundry menu shows.
pub enum Shown {
    /// A drawn window: a button id is resolved through the targets.
    Window(Targets),
    CargoWindow(Targets, u32),
    /// A mob seller's window, with its pending cart.
    Seller(Targets, crate::core::mobs::seller::Session),
}

/// A screen a player has open.
pub struct Open {
    /// The camp, by leader and name.
    pub camp: CampKey,
    pub screen: Screen,
    pub shown: Shown,
    /// The menu's container id, once known.
    pub window: Option<i32>,
}

/// Opens `screen` of the player's camp (the nearest one they're admitted to).
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, screen: Screen) -> Result<(), Text> {
    let uuid = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let camp_id = with_state(|s| camp_of(s, uuid, at).map(|i| (s.camps[i].owner, s.camps[i].name.clone())));
    // FACTIONS-EVO U1 (begin): a player without a camp may still open Factions.
    let camp_id = match camp_id {
        Some(id) => id,
        None if matches!(screen, Screen::Factions { .. }) || ui::tutorial::is_screen(screen) => no_camp(),
        None => return Err(tr!("message.foundry_settlements.no_camp", "You have no camp.")),
    };
    // FACTIONS-EVO U1 (end)
    show(host, player, camp_id, screen, MenuReplace::CloseFirst, 0)
}

/// Opens `screen` of a camp the caller has already chosen and checked the player may see (a hut block
/// opens its own colony's window, which need not be the nearest one).
pub(crate) fn open_in(host: &mut dyn ServerHost, player: PlayerRef, camp_id: CampKey, screen: Screen) -> Result<(), Text> {
    show(host, player, camp_id, screen, MenuReplace::CloseFirst, 0)
}

pub(crate) fn colonist_interact_target(s: &State, uuid: u128) -> Option<(CampKey, crate::core::ColonistId)> {
    s.camps.iter().find_map(|c| c.by_uuid(uuid).map(|id| ((c.owner, c.name.clone()), id)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PersonRoute {
    Trade,
    Colonist(crate::core::ColonistId),
    Card,
}

fn person_interact_target(s: &State, uuid: u128, viewer: u128) -> Option<(CampKey, PersonRoute)> {
    s.camps.iter().find_map(|camp| {
        let key = (camp.owner, camp.name.clone());
        if let Some(caravan) = camp.trade.caravan.as_ref().filter(|caravan| caravan.uuid == uuid) {
            return Some((key, if caravan.departing { PersonRoute::Card } else { PersonRoute::Trade }));
        }
        if let Some(id) = camp.by_uuid(uuid) {
            return Some((key, if !camp.admits(viewer) || camp.colonists[camp.index(id)?].prisoner.is_some() { PersonRoute::Card } else { PersonRoute::Colonist(id) }));
        }
        if camp.trade.guests.iter().any(|guest| guest.uuid == uuid) || camp.visitor.as_ref().is_some_and(|v| v.uuid == uuid) {
            return Some((key, PersonRoute::Card));
        }
        None
    })
}

pub fn colonist_interact(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.kind != super::COLONIST {
        return None;
    }
    let id = u32::try_from(event.entity).ok();
    let uuid = id.and_then(|id| host.entity(id)).and_then(|entity| entity.uuid(host));
    if event.hand == Hand::Main {
        if let Some(player) = host.players().acting_player() {
            let target = uuid.and_then(|uuid| try_with_state(|s| person_interact_target(s, uuid, player.uuid())).flatten());
            let Some((camp_id, route)) = target else { return Some(InteractionResult::Success) };
            let screen = match route {
                PersonRoute::Trade => Some(Screen::Trade),
                PersonRoute::Colonist(id) => Some(Screen::Colonist(id)),
                PersonRoute::Card => uuid.map(Screen::Person),
            };
            if let Some(screen) = screen {
                let _ = open_in(host, player, camp_id, screen);
            }
        }
    }
    Some(InteractionResult::Success)
}

/// The animal window: a colony animal's own colony, else the player's nearest one or none. False when refused.
pub(crate) fn open_animal(host: &mut dyn ServerHost, player: PlayerRef, animal: u128, data: &crate::core::animals::AnimalData) -> bool {
    let uuid = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let camp_id = try_with_state(|s| {
        let camp = match data.owner {
            Some(crate::core::animals::Owner::Colony(id)) => s.camps.iter().find(|c| c.colony_id == id),
            _ => camp_of(s, uuid, at).map(|i| &s.camps[i]),
        };
        super::animals::window::may_open(&*host, s, camp, uuid, data).then(|| camp.map_or_else(no_camp, |c| (c.owner, c.name.clone())))
    })
    .flatten();
    camp_id.is_some_and(|id| show(host, player, id, Screen::Animal(animal), MenuReplace::CloseFirst, 0).is_ok())
}

/// W1-abandoned: opens the Reactivate window for an ownerless or fully-abandoned town hall at `pos`.
pub(crate) fn open_reactivate(host: &mut dyn ServerHost, player: PlayerRef, pos: crate::core::Pos) -> Result<(), Text> {
    show(host, player, no_camp(), Screen::Reactivate { pos }, MenuReplace::CloseFirst, 0)
}

/// A mob seller's trade window (`mobs::seller`).
pub(crate) fn open_seller(host: &mut dyn ServerHost, player: PlayerRef, mob: u128) -> Result<(), Text> {
    show(host, player, no_camp(), Screen::Seller { mob }, MenuReplace::CloseFirst, 0)
}

pub(crate) fn open_battery_buffer(host: &mut dyn ServerHost, player: PlayerRef, pos: crate::core::Pos) -> Result<(), Text> {
    show(host, player, no_camp(), Screen::BatteryBuffer { pos }, MenuReplace::CloseFirst, 0)
}

/// Builds the window and (re)opens the menu.
fn show(host: &mut dyn ServerHost, player: PlayerRef, camp_id: CampKey, screen: Screen, replace: MenuReplace, scroll: u16) -> Result<(), Text> {
    let screen = ui::registry::canonical_screen(screen);
    let uuid = player.uuid();
    let gone = || if matches!(screen, Screen::Room(_)) { tr!("message.foundry_settlements.room_gone", "That room is gone.") } else { tr!("message.foundry_settlements.screen_gone", "That screen is gone.") };
    let failed = |e: String| tr!("message.foundry_settlements.screen_failed", "The screen couldn't open: %s", e);
    super::tutorial::opening(host, player, screen);
    with_state(|s| opening_window(s, uuid, &replace));
    if screen == Screen::Research {
        with_state(|s| {
            let entering = matches!(replace, MenuReplace::CloseFirst) || s.screens.get(&uuid).is_none_or(|open| open.screen != Screen::Research || open.camp != camp_id);
            if entering {
                if let Some(camp) = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1 && c.admits(uuid)) {
                    if let Some(branch) = ui::research::running_branch(camp) { camp.research.view = (branch, 0); }
                }
            }
        });
    }
    let viewer_pos = player.body(&*host).and_then(|b| b.entity().position(&*host)).map(crate::core::camp::block_of);
    let now = host.level(DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    // FACTIONS-EVO U1 / W1-abandoned: campless windows (Factions without a camp, Reactivate).
    let mut seller = None;
    let (mut view, targets) = if is_campless(&camp_id) {
        match screen {
            Screen::Factions { faction, pane } => {
                let seed = host.level(DIMENSION).and_then(|l| l.seed(&*host)).unwrap_or(0) as u64;
                with_state(|s| {
                    let roster = s.roster.clone().unwrap_or_else(|| crate::core::diplomacy::Roster::for_world(seed, s.camps.iter().map(|c| &c.factions)));
                    ui::factions::view_campless(&roster, &s.evolution.evolution, faction, pane, scroll)
                })
            }
            Screen::BatteryBuffer { pos } => super::battery::window_view(host, player, pos).ok_or_else(gone)?,
            Screen::Reactivate { pos } => {
                let existing = with_state(|s| {
                    s.camps
                        .iter()
                        .find(|c| c.hall == Some(pos) && c.fully_abandoned)
                        .map(|c| c.name.clone())
                });
                let takeover = existing.is_some();
                let tags = host
                    .level(DIMENSION)
                    .map(|l| biome_tags_at(&*host, l, pos))
                    .unwrap_or_default();
                let (name, story_key) = crate::core::abandon::reactivate_proposal(pos, &tags, existing.as_deref());
                ui::build::reactivate_view(pos, &name, &story_key, takeover, scroll)
            }
            Screen::Animal(animal) => {
                let live = with_state(|s| {
                    let mut live = Live::default();
                    super::mobs::pack::populate_live(host, s, Some(player), animal, &mut live);
                    super::animals::window::populate(host, s, &camp_id, uuid, animal, &mut live);
                    live
                });
                let none = crate::core::camp::Camp::new(0, "", [0, 0, 0]);
                ui::build::view(&none, screen, uuid, &live, scroll).ok_or_else(gone)?
            }
            Screen::Seller { mob } => {
                let in_place = matches!(replace, MenuReplace::InPlace);
                let (view, targets, session) = super::mobs::seller::view(&super::mobs::seller::Game, host, uuid, mob, in_place, scroll).ok_or_else(gone)?;
                seller = Some(session);
                (view, targets)
            }
            _ if ui::tutorial::is_screen(screen) => super::tutorial::campless_view(&*host, uuid, scroll).ok_or_else(gone)?,
            _ => return Err(gone()),
        }
    } else {
        with_camp(host, &camp_id, screen, uuid, viewer_pos, |camp, live| ui::build::view(camp, screen, uuid, live, scroll)).ok_or_else(gone)?
    };
    let screen = if matches!(screen, Screen::Build(_)) { targets.screen } else { screen };
    let offer_base = if ui::registry::tab_of_screen(screen).is_some_and(|t| t.id == ui::body::INVENTORY.id)
        && targets.rows.iter().any(|click| matches!(click, Click::CargoDrop { .. })) {
        match &mut view.body {
            ui::view::Body::Colonist(paper) => {
                let base = cargo_drop::allocate_offers(paper.rows.len());
                paper.offer_base = base.unwrap_or(0);
                base
            }
            _ => None,
        }
    } else { None };
    let encoded = (screen == Screen::Activity).then(|| view.encode());
    let menu = window::open(host, player, &view, replace).map_err(failed)?;
    // A veto by another mod leaves the old window as it was.
    let Some(menu) = menu else { return Ok(()) };
    let window = menu.container_id(&*host);
    with_state(|s| {
        let shown = match (seller, offer_base) {
            (Some(session), _) => Shown::Seller(targets, session),
            (None, Some(base)) => Shown::CargoWindow(targets, base),
            (None, None) => Shown::Window(targets),
        };
        s.screens.insert(uuid, Open { camp: camp_id, screen, shown, window });
        super::tutorial::opened(s, uuid, screen);
    });
    if let Some(bytes) = encoded {
        activity_cache(|m| m.insert(uuid, (now, scroll, bytes)));
    } else {
        activity_cache(|m| m.remove(&uuid));
    }
    Ok(())
}

/// Runs `f` on the camp with the live numbers `screen` shows (read through a world view).
fn with_camp<R>(host: &mut dyn ServerHost, camp_id: &CampKey, screen: Screen, viewer: u128, viewer_pos: Option<crate::core::Pos>, f: impl FnOnce(&crate::core::camp::Camp, &Live) -> Option<R>) -> Option<R> {
    let level = host.level(DIMENSION)?;
    with_state(|state| {
        let i = state.camps.iter().position(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        let mut camp = std::mem::replace(&mut state.camps[i], crate::core::camp::Camp::new(0, "", [0, 0, 0]));
        let mut herd_live = Vec::new();
        if matches!(screen, Screen::Animals(_) | Screen::HutAnimals(_)) {
            for row in &camp.herd {
                let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(row.uuid)) else { continue };
                if entity.is_alive(&*host) != Some(true) { continue; }
                let Some(data) = super::animals::read(host, entity) else { continue };
                let (baby, health) = super::animals::herd::vitals(host, entity);
                let rules = super::animals::tame::snapshot_settings();
                let hunger = super::animals::def(&*host, &row.kind)
                    .filter(|_| rules.animals && rules.hunger)
                    .map(|def| crate::core::animals::hunger::hunger_stage(&data, &def, baby.unwrap_or(false)));
                herd_live.push(crate::core::animals::ui_tab::HerdLive { uuid: row.uuid, baby, health, data, hunger });
            }
        }
        let mut herd_homes: Vec<crate::core::animals::ui_animal::HerdKind> = Vec::new();
        let release_armed: Vec<u128> = state.animal_release_confirm.iter()
            .filter(|((camp, who, _), at)| camp == camp_id && *who == viewer && at.elapsed() < std::time::Duration::from_secs(5))
            .map(|((_, _, animal), _)| *animal)
            .collect();
        if matches!(screen, Screen::HutAnimals(_)) {
            for row in &camp.herd {
                if herd_homes.iter().any(|h| h.kind == row.kind) { continue; }
                let Some(def) = super::animals::def(&*host, &row.kind) else { continue };
                if let Some(home) = def.herd.clone() {
                    let trains = crate::core::animals::ui_animal::learnable(&def).contains(&true);
                    herd_homes.push(crate::core::animals::ui_animal::HerdKind { kind: row.kind.clone(), home, trains });
                }
            }
        }
        let mut uuids = HashMap::new();
        let mut entities = HashMap::new();
        for c in &camp.colonists {
            uuids.insert(c.id, c.uuid);
            if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) {
                entities.insert(c.id, e);
            }
        }
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let asks = (screen == Screen::Asks).then(|| super::colonist_requests::for_camp(&*host, &camp));
        let mut w = world::SunriseWorld { traversal: camp.colonists.iter().map(|c| (c.id, c.body.traversal())).collect(),
            host: RefCell::new(&mut *host),
            level,
            entities,
            cargo: &mut state.cargo,
            known: RefCell::new(&mut state.creatures),
            uuids,
            hands: None,
            time,
            night: false,
            power: None,
        };
        let herd_training_on = super::animals::tame::snapshot_settings().training;
        let mut live = Live { viewer_pos, herd: herd_live, herd_homes, herd_training_on, release_armed, asks, data_tabs: super::data_tabs::snapshot(), ..Default::default() };
        if screen == Screen::Animals(1) {
            live.wild = crate::core::animals::ui_tab::wild_animals(&camp, &w);
            let borrow = w.host.borrow();
            let host: &dyn ServerHost = &**borrow;
            live.wild.retain(|a| level.entity_by_uuid(host, EntityUuid(a.uuid)).is_some_and(|e| !super::animals::tame::has_forbidden_tags(host, e)));
        }
        if screen == Screen::Animals(2) {
            live.pen_grass = super::animals::pens::grass_cells(&**w.host.borrow(), level, &camp);
        }
        if screen == Screen::Caravans {
            live.caravan_route = crate::core::caravan_route::preview(&camp, &w);
        }
        if screen == Screen::Research {
            live.research_stock = crate::core::ui::research::selected_stock(&camp, &w);
        }
        if let Screen::Corpse(id) = screen {
            if let Some(cargo) = camp.corpses.iter().find(|c| c.id == id).and_then(|c| w.cargo.get(&c.gear_key)) {
                let host = w.host.borrow();
                live.corpse_loot = cargo.stacks.iter().map(|s| (s.item().id(&**host).unwrap_or_default().to_owned(), s.count(), cargo_drop::snapshot(&**host, s))).collect();
            }
        }
        for c in &camp.colonists {
            if let Some((h, m)) = w.health(c.id) {
                live.health.push((c.id, h, m));
            }
            if screen == Screen::Activity {
                if let Some(p) = w.colonist_pos(c.id) {
                    live.positions.push((c.id, crate::core::camp::block_of(p)));
                }
            }
            if matches!(screen, Screen::Colonist(id) | Screen::ColonistTab(id, _) if id == c.id) || matches!(screen, Screen::Tab { window: ui::registry::Window::Body, target, .. } if target == c.id.0) {
                live.gear.push((c.id, w.equipment(c.id).into_iter().collect()));
                if let Some(cargo) = w.cargo.get(&c.uuid) {
                    live.inventory.push((c.id, cargo.stacks.iter().map(|stack| (stack.item().id(&**w.host.borrow()).unwrap_or_default().to_owned(), stack.count())).collect()));
                    live.cargo_snapshots.push((c.id, cargo.stacks.iter().map(|stack| cargo_drop::snapshot(&**w.host.borrow(), stack)).collect()));
                }
            }
        }
        if matches!(screen, Screen::WorkOrders(_) | Screen::Hut(_) | Screen::HutTab(..) | Screen::Build(_) | Screen::Tab { window: ui::registry::Window::Hut | ui::registry::Window::Build, .. }) {
            for o in camp.orders.iter().filter(|o| !o.done) {
                let (placed, total) = camp.order_progress(o, &w);
                live.orders.push((o.id, placed, total));
            }
        }
        // The overview's food, the stock the stock window lists, and the bills of the body sheet and the operations windows are
        // judged by (the doctor's medicine and parts).
        let bills = ui::registry::tab_of_screen(screen).is_some_and(|t| t.id == ui::body::OPERATIONS.id);
        if bills || matches!(screen, Screen::Camp | Screen::Stock | Screen::Trade | Screen::Bench | Screen::Butcher(_) | Screen::Golems | Screen::Operations(_) | Screen::OperationPart(..) | Screen::Build(_) | Screen::Caravans) {
            if camp.rt.stockpiles.is_empty() && matches!(screen, Screen::Stock | Screen::Trade | Screen::Camp | Screen::Bench | Screen::Butcher(_) | Screen::Caravans) {
                camp.plan(&mut w);
            }
            for &p in &camp.rt.stockpiles {
                for (k, v) in w.container(p).unwrap_or_default() {
                    *live.stock.entry(k).or_default() += v;
                }
            }
            if let Screen::Butcher(table) = screen {
                live.nearby_stock = crate::core::ui::butcher::nearby_stock(&camp, &w, table);
            }
            if screen == Screen::Stock {
                live.stock_entries = crate::core::stock::aggregate(&camp, &w, true);
            } else if screen == Screen::Trade {
                live.stock_entries = crate::core::stock::aggregate(&camp, &w, false);
            }
        }
        let graveyard = matches!(screen, Screen::Hut(wp) | Screen::HutTab(wp, _) | Screen::Tab { window: ui::registry::Window::Hut, target: wp, .. } if camp.workplaces.iter().any(|p| p.id == wp && p.building_id() == "graveyard"));
        if graveyard || matches!(screen, Screen::Corpse(_) | Screen::Memorials) {
            let serum = crate::core::revival::SERUM_ITEM;
            live.stock.insert(serum.to_owned(), camp.stock(&w, serum));
        }
        if let Screen::Recipe(target) = screen {
            if camp.rt.stockpiles.is_empty() {
                camp.plan(&mut w);
            }
            live.make = crate::core::ui::recipe_tree::gather(&camp, &w, super::recipes::registry().as_deref(), target);
        }
        if matches!(screen, Screen::StockStorage(_)) {
            let mut seen = std::collections::BTreeSet::new();
            for &pos in camp.colony_chests.known.iter().chain(camp.rt.stockpiles.iter()) {
                let Some(members) = camp.storage_access_members(&w, pos) else { continue };
                if members.iter().any(|p| seen.contains(p)) { continue; }
                let kept_out = members.iter().any(|p| camp.colony_chests.kept_out.contains(p));
                seen.extend(members);
                live.storage_access.push((pos, kept_out));
            }
        }
        if matches!(screen, Screen::Build(_)) && camp.rt.mods.is_empty() {
            camp.rt.mods = crate::core::blueprint::MOD_BLOCKS.iter().map(|m| m.block).filter(|b| w.installed(b)).map(str::to_owned).collect();
        }
        drop(w);
        // The hut window's materials: the styled buildings the adapter knows (Upgrade builds the next level,
        // Repair and Remove the standing one).
        if let Screen::Hut(wp) | Screen::HutTab(wp, _) | Screen::Tab { window: ui::registry::Window::Hut, target: wp, .. } = screen {
            if let Some(wk) = camp.workplaces.iter().find(|p| p.id == wp) {
                let build = |level: u8| match wk.style.as_deref().and_then(|st| super::buildings::styled(&*host, st, wk.building_id(), level)) {
                    Some(bp) => bp.bill(),
                    None => crate::core::blueprint::hut(wk.work, level).bill(),
                };
                let next = if wk.tier < crate::core::blueprint::MAX_TIER { build(wk.tier + 1) } else { Default::default() };
                live.hut_bills.push(screens::HutBill { wp, next, standing: build(wk.tier) });
            }
        }
        // FACTIONS-EVO U1 (begin)
        if matches!(screen, Screen::Factions { .. }) {
            live.evolution = state.evolution.evolution;
            live.roster = state.roster.clone();
        }
        // FACTIONS-EVO U1 (end)
        if screen == Screen::Infestation {
            super::infest::view::populate(&*host, &camp, &mut live);
        }
        if ui::tutorial::is_screen(screen) {
            live.tutorial = Some(super::tutorial::live(&*host, state, viewer));
        }
        if screen == Screen::Golems {
            live.golems = super::mobs::golems::count_colony_golems(host, level, camp.colony_id, &crate::core::claims::Claim::of(&camp));
        }
        if let Screen::Animal(animal_uuid) = screen {
            let player = host.player(viewer);
            super::mobs::pack::populate_live(host, state, player, animal_uuid, &mut live);
            super::animals::window::populate(host, state, camp_id, viewer, animal_uuid, &mut live);
        }
        let out = f(&camp, &live);
        state.camps[i] = camp;
        out
    })
}

/// Whether the server takes `click` from `uuid` in this window: membership, the butcher table's claim and the rank it needs.
pub(crate) fn press_allowed(s: &State, uuid: u128, camp_id: &CampKey, screen: Screen, click: &Click) -> bool {
    // A trader's window belongs to no camp; `seller::press` checks the deal itself.
    if is_campless(camp_id) {
        return matches!(click, Click::Open(_) | Click::Close | Click::ReactivateCreate { .. }) || matches!((screen, click), (Screen::Seller { .. }, Click::Seller(_)));
    }
    s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1).is_some_and(|camp| refusal(camp, uuid, screen, click).is_none())
}

/// `None`: the press may act; `Some(next)`: refused, showing `next` (`None` closes).
fn refusal(camp: &crate::core::camp::Camp, uuid: u128, screen: Screen, click: &Click) -> Option<Option<Screen>> {
    if !camp.admits(uuid) || matches!(screen, Screen::Butcher(pos) if !crate::core::claims::Claim::of(camp).holds(pos)) {
        return Some(None);
    }
    (!screens::may_click(camp, uuid, click)).then_some(Some(screen))
}

/// Applies `click` for `uuid` in their camp and says what to show next (`None` closes). Only the
/// leader and invited players may change a camp, and every change needs the right of the player's
/// rank (MANAGE_HUTS; EDIT_PERMISSIONS for the ranks page): a Friend may look, not manage. Checked here
/// on the server for every click or button.
pub(crate) fn run_click(s: &mut State, uuid: u128, camp_id: &CampKey, screen: Screen, click: &Click, right: bool, styled: screens::Styled) -> Option<Screen> {
    // FACTIONS-EVO U1 (begin): campless factions window allows navigation and close only.
    if is_campless(camp_id) {
        return match click {
            Click::Open(to @ Screen::Factions { .. }) => Some(*to),
            Click::Close | Click::Open(_) => None,
            _ => Some(screen),
        };
    }
    // FACTIONS-EVO U1 (end)
    let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
    if let Some(next) = refusal(camp, uuid, screen, click) {
        return next;
    }
    // KIDNAP K7b: queue spy checks with the clicking player's UUID so rank and double-click gating stay exact.
    if let Click::Spy { record, use_goodwill } = click {
        if crate::core::rumour::queue_spy(camp, *record, uuid, *use_goodwill).is_ok() {
            s.dirty = true;
        }
        return Some(screen);
    }
    let changes = !matches!(click, Click::Nothing | Click::Open(_) | Click::Close | Click::ResearchView { .. });
    let next = screens::apply_by(camp, uuid, screen, click, right, styled);
    if matches!(click, Click::PermPlayer { .. } | Click::PermToggle { .. }) {
        super::townhall::refresh(&s.camps);
    }
    if changes {
        s.dirty = true;
    }
    next
}

/// Queues the next page for the next tick (a menu opened inside a click is only staged and never shows),
/// or closes the player's menu.
fn go_next(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: CampKey, from: Screen, next: Option<Screen>, scroll: u16) {
    match next {
        // The same window again (a toggle, an order, a room picked in the rooms table): keep the list where it was.
        Some(to) => {
            let same = to == from || matches!((from, to), (Screen::Rooms | Screen::Room(_), Screen::Room(_)) | (Screen::Schedule { .. }, Screen::Schedule { .. }));
            with_state(|s| s.redraw.push((uuid, camp_id, to, if same { scroll } else { 0 })))
        }
        None => {
            with_state(|s| s.screens.remove(&uuid));
            if let Some(menu) = player.container_menu(&*host) {
                let _ = menu.close_container(host);
            }
        }
    }
}

/// A button of a drawn window, pressed by `uuid` (called from the window Part). Refused while the state is
/// held (a press made inside a host call under the lock is not a player's), for an id that isn't an action
/// of the window the player has open, and for anything their rank may not do.
pub(crate) fn window_button(host: &mut dyn ServerHost, uuid: u128, raw: i32) -> bool {
    if !click_allowed() {
        return false;
    }
    let Some(id) = Id::decode(raw) else { return false };
    let Some((camp_id, screen, click)) = with_state(|s| {
        if id.act == ui::ids::Act::CargoOffer { consume_cargo_offer(s, uuid, id) } else { window_click(s, uuid, id) }
    }) else { return false };
    let Some(player) = host.player(uuid) else { return false };
    let allowed = with_state(|s| press_allowed(s, uuid, &camp_id, screen, &click));
    if let Click::Custom { owner, code, arg } = click
        && ui::registry::tab_id(ui::tutorial::ID) == Some(owner)
    {
        super::tutorial::press(host, player, code, arg);
        go_next(host, player, uuid, camp_id, screen, Some(screen), id.scroll);
        return allowed;
    }
    with_state(|s| super::tutorial::clicked(s, uuid, &camp_id, &click));
    if let (Screen::BatteryBuffer { pos }, Click::BatterySlot { pos: target, slot, extract }) = (screen, &click) {
        if pos == *target {
            super::battery::window_press(host, player, pos, usize::from(*slot), *extract);
            go_next(host, player, uuid, camp_id, screen, Some(screen), 0);
        }
        return allowed && pos == *target;
    }
    if let (Screen::Seller { mob }, Click::Seller(act)) = (screen, &click) {
        super::mobs::seller::press(&super::mobs::seller::Game, host, uuid, mob, act, id.scroll);
        return allowed;
    }
    if matches!(screen, Screen::Animal(_) | Screen::HutAnimals(_))
        && matches!(click, Click::Animal(_) | Click::Mob(crate::core::mobs::MobClick::PackLoad { .. } | crate::core::mobs::MobClick::PackUnload { .. }))
    {
        let next = super::animals::window::click(host, player, uuid, &camp_id, screen, &click);
        go_next(host, player, uuid, camp_id, screen, next, id.scroll);
        return allowed;
    }
    if matches!(screen, Screen::Animals(_)) && let Click::Animal(ref animal_click @ (crate::core::animals::AnimalClick::SetOrder { .. } | crate::core::animals::AnimalClick::Slaughter { .. } | crate::core::animals::AnimalClick::ToggleTame { .. })) = click {
        handle_herd_click(host, player, uuid, &camp_id, screen, animal_click, id.scroll);
        return allowed;
    }
    if screen == Screen::Golems && let Click::Mob(crate::core::mobs::MobClick::OrderGolem { kind, pos }) = click {
        if let Some(level) = host.level(DIMENSION) {
            let living = with_state(|s| {
                s.camps
                    .iter()
                    .find(|c| c.owner == camp_id.0 && c.name == camp_id.1)
                    .map(|c| (c.colony_id, crate::core::claims::Claim::of(c)))
            })
            .map_or(0, |(cid, claim)| super::mobs::golems::count_colony_golems(host, level, cid, &claim));
            let mut ordered = false;
            let next = with_state(|s| {
                let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
                if !camp.admits(uuid) {
                    return None;
                }
                if camp.can(uuid, crate::core::permissions::Action::ManageHuts)
                    && crate::core::mobs::golems::order(camp, kind, pos, living).is_some()
                {
                    s.dirty = true;
                    ordered = true;
                }
                Some(screen)
            });
            go_next(host, player, uuid, camp_id, screen, next, id.scroll);
            return ordered;
        }
    }
    if let Screen::Butcher(pos) = screen {
        let entity = player.body(&*host).map(|b| b.entity());
        let near = entity.and_then(|e| e.position(&*host)).is_some_and(|at| {
            let d = [at[0] - f64::from(pos[0]) - 0.5, at[1] - f64::from(pos[1]) - 0.5, at[2] - f64::from(pos[2]) - 0.5];
            d.iter().map(|v| v * v).sum::<f64>() <= 64.0
        });
        let present = entity.and_then(|e| e.level(&*host)).filter(|level| level.dimension().id(&*host) == Some(DIMENSION)).and_then(|l| l.block_state(&*host, pos)).and_then(|s| s.block().id(&*host)).is_some_and(|id| id == crate::core::animals::BUTCHER_TABLE);
        if !near || !present { return false }
    }
    // REPAIR-RP2 / REPAIR-RP5
    if matches!(click, Click::DamageClear { .. } | Click::DamageRepair { .. }) {
        super::damage::drain_now(host);
    }
    // FACTIONS-EVO U1 (begin): gift takes one stack of emeralds from the player's inventory.
    if let Click::FactionGift { faction } = click {
        handle_faction_gift(host, player, uuid, camp_id, screen, faction, id.scroll);
        return allowed;
    }
    // FACTIONS-EVO U1 (end)
    if let Click::GearSlot { id: colonist, slot } = click {
        handle_gear_slot(host, player, uuid, camp_id, screen, colonist, slot, id.scroll);
        return allowed;
    }
    let taking = match click {
        Click::CorpseTake { corpse, slot, ref snapshot } => Some((corpse, Some((slot, snapshot.as_slice())))),
        Click::CorpseTakeAll { corpse } => Some((corpse, None)),
        _ => None,
    };
    if let Some((corpse, one)) = taking {
        let took = cargo_drop::loot(host, player, &camp_id, screen, corpse, one);
        go_next(host, player, uuid, camp_id, screen, Some(screen), id.scroll);
        return allowed && took;
    }
    if let Click::CargoDrop { id: colonist, slot, ref snapshot, hand_over } = click {
        let moved = cargo_drop::handle(host, player, &camp_id, screen, colonist, slot, snapshot, hand_over);
        go_next(host, player, uuid, camp_id, screen, Some(screen), 0);
        return allowed && moved;
    }
    // W1-abandoned: Create button on the Reactivate window claims or takes over the colony.
    if let Click::ReactivateCreate { pos } = click {
        return handle_reactivate_create(host, player, uuid, pos);
    }
    if let Click::BuildSelect { entry_id } = click {
        return handle_build_select(host, player, uuid, camp_id, screen, &entry_id);
    }
    if let Click::BuildDeconstruct = click {
        return handle_build_deconstruct(host, player, uuid, camp_id, screen);
    }
    if matches!(click, Click::ZoneRemoveMode) {
        return handle_zone_mode(host, player, uuid, camp_id, screen, false);
    }
    if let Click::Area(ref act) = click {
        return handle_area(host, player, uuid, camp_id, screen, act, id);
    }
    if matches!(click, Click::ZoneRename) {
        return handle_zone_mode(host, player, uuid, camp_id, screen, true);
    }
    if let Click::ToggleStorage { pos } = click {
        toggle_storage(host, uuid, &camp_id, pos);
        go_next(host, player, uuid, camp_id, screen, Some(screen), id.scroll);
        return allowed;
    }
    if let Click::CraftOrder { target } = click {
        order_craft(host, player, uuid, &camp_id, target);
        go_next(host, player, uuid, camp_id, screen, Some(screen), id.scroll);
        return allowed;
    }
    if let Click::RevivalMark { corpse, pos, mark } = click {
        set_revival_mark(host, uuid, &camp_id, corpse, pos, mark);
        go_next(host, player, uuid, camp_id, screen, Some(screen), id.scroll);
        return allowed;
    }
    if let Click::Ask(ref ask) = click {
        let next = super::colonist_requests::handle_click(host, player, &camp_id, ask);
        go_next(host, player, uuid, camp_id, screen, next.or(Some(screen)), id.scroll);
        return allowed;
    }
    let lookup = &*host;
    let fence = matches!(click, Click::Draft { .. }).then(super::potion_execution::fence_orders);
    let ((next, changed), reply) = with_state(|s| {
        let done = run_click_tracking_draft(s, uuid, &camp_id, screen, &click, id.right, &|st, b, l| super::buildings::styled(lookup, st, b, l));
        let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1);
        (done, camp.and_then(|c| c.rt.click_reply.take()))
    });
    if let Some(actor) = changed { super::potion_execution::cancel(actor); }
    drop(fence);
    if let Some(why) = reply {
        let _ = player.tell(host, super::lang::text(&why));
    }
    go_next(host, player, uuid, camp_id, screen, next, id.scroll);
    allowed
}

fn draft_state(s: &State, camp_id: &CampKey, click: &Click) -> Option<(u128, bool)> {
    let Click::Draft { id, .. } = click else { return None };
    let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
    let c = &camp.colonists[camp.index(*id)?];
    Some((c.uuid, c.drafted))
}

fn run_click_tracking_draft(s: &mut State, uuid: u128, camp_id: &CampKey, screen: Screen, click: &Click, right: bool, styled: screens::Styled) -> (Option<Screen>, Option<u128>) {
    let before = draft_state(s, camp_id, click);
    let next = run_click(s, uuid, camp_id, screen, click, right, styled);
    let after = draft_state(s, camp_id, click);
    let changed = match (before, after) {
        (Some((actor, old)), Some((same, new))) if actor == same && old != new => Some(actor),
        _ => None,
    };
    (next, changed)
}

fn handle_herd_click(host: &mut dyn ServerHost, player: PlayerRef, viewer: u128, camp_id: &CampKey, screen: Screen, click: &crate::core::animals::AnimalClick, scroll: u16) {
    use crate::core::animals::AnimalClick;
    let animal_uuid = match click { AnimalClick::SetOrder { uuid, .. } | AnimalClick::Slaughter { uuid } | AnimalClick::ToggleTame { uuid } => *uuid, _ => return };
    let entity = host.level(DIMENSION).and_then(|l| l.entity_by_uuid(&*host, EntityUuid(animal_uuid)));
    if matches!(screen, Screen::Animals(_)) {
        if let Some(entity) = entity.filter(|e| e.is_alive(&*host) == Some(true)) {
            let data = super::animals::read(host, entity);
            if screen == Screen::Animals(1) {
                mark_wild_animal(host, viewer, &camp_id, entity, click, &data.unwrap_or_default());
            } else if let Some(mut data) = data {
                let def = super::animals::def(&*host, &crate::engine::kind_of(&*host, entity));
                with_state(|s| {
                    let Some(camp) = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1) else { return };
                    if !crate::core::animals::ui_tab::eligible(camp, viewer, animal_uuid, &data) { return; }
                    let caravan = camp.animal_on_caravan(animal_uuid);
                    let Some(row) = camp.herd.iter_mut().find(|a| a.uuid == animal_uuid) else { return };
                    match click {
                        AnimalClick::SetOrder { order, .. } => {
                            let expected = match data.order { crate::core::animals::Order::Free => crate::core::animals::Order::Follow, crate::core::animals::Order::Follow => crate::core::animals::Order::Stay, crate::core::animals::Order::Stay => crate::core::animals::Order::Free };
                            if *order != expected { return; }
                            data.order = *order;
                            if super::animals::write(host, entity, &data) { row.data = data; s.dirty = true; }
                        }
                        AnimalClick::Slaughter { .. } => {
                            if !row.marks.slaughter && (caravan || !crate::core::animals::herd::may_slaughter(&data, def.as_ref())) { return; }
                            if !row.marks.slaughter && data.bonded.is_some() && !super::state::confirm_herd_slaughter(&mut s.herd_slaughter_confirm, camp_id, viewer, animal_uuid, std::time::Instant::now()) { return; }
                            s.herd_slaughter_confirm.remove(&(camp_id.clone(), viewer, animal_uuid));
                            row.data = data;
                            row.marks.slaughter = !row.marks.slaughter;
                            s.dirty = true;
                        }
                        _ => {}
                    }
                });
            }
        }
    }
    go_next(host, player, viewer, camp_id.clone(), screen, Some(screen), scroll);
}

/// The Wild page's marks: the animal must be a loaded tameable one inside this camp's claim.
fn mark_wild_animal(host: &mut dyn ServerHost, viewer: u128, camp_id: &CampKey, entity: EntityRef, click: &crate::core::animals::AnimalClick, data: &crate::core::animals::AnimalData) {
    let kind = crate::engine::kind_of(&*host, entity);
    let Some(def) = super::animals::def(&*host, &kind).filter(|d| d.tameable()) else { return };
    let flags = super::animals::table::get(entity.id().get());
    if flags.corpse {
        return;
    }
    let refused = flags.tamed || super::animals::tame::has_forbidden_tags(&*host, entity);
    let hostile = crate::core::animals::data::is_hostile(matches!(entity.classification(&*host), Some(MobCategory::Monster)), Some(&def));
    let huntable = !hostile && crate::core::animals::data::is_huntable(&kind, Some(&def));
    let Some(at) = entity.position(&*host) else { return };
    let pos = crate::core::camp::block_of(at);
    let name = entity.name(&*host).filter(|n| !n.is_empty()).unwrap_or_else(|| crate::core::short(&kind).replace('_', " "));
    with_state(|s| {
        let Some(camp) = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1) else { return };
        if crate::core::claims::Claim::of(camp).holds(pos) && crate::core::animals::ui_tab::mark_wild(camp, viewer, click, crate::core::animals::ui_tab::WildTarget { kind, name, pos, refused, huntable }, data) {
            s.dirty = true;
        }
    });
}

fn toggle_storage(host: &mut dyn ServerHost, uuid: u128, camp_id: &CampKey, pos: crate::core::Pos) {
    let Some(level) = host.level(DIMENSION) else { return };
    with_state(|state| {
        let Some(i) = state.camps.iter().position(|c| c.owner == camp_id.0 && c.name == camp_id.1) else { return };
        let mut camp = std::mem::replace(&mut state.camps[i], crate::core::camp::Camp::new(0, "", [0, 0, 0]));
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let w = world::SunriseWorld { traversal: Default::default(), host: RefCell::new(&mut *host), level, entities: HashMap::new(), cargo: &mut state.cargo, known: RefCell::new(&mut state.creatures), uuids: HashMap::new(), hands: None, time, night: false, power: None };
        if camp.toggle_storage_access(&w, uuid, pos) { state.dirty = true; }
        state.camps[i] = camp;
    });
}

/// #711: a player orders what a recipe tree shows; `craft_make` checks the rank and says how it went.
fn order_craft(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: &CampKey, target: ui::recipe_tree::RecipeRef) {
    let Some(level) = host.level(DIMENSION) else { return };
    let line = with_state(|state| {
        let i = state.camps.iter().position(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        let (item, amount) = ui::recipe_tree::resolve(&state.camps[i], target)?;
        let mut camp = std::mem::replace(&mut state.camps[i], crate::core::camp::Camp::new(0, "", [0, 0, 0]));
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let mut w = world::SunriseWorld { traversal: Default::default(), host: RefCell::new(&mut *host), level, entities: HashMap::new(), cargo: &mut state.cargo, known: RefCell::new(&mut state.creatures), uuids: HashMap::new(), hands: None, time, night: false, power: None };
        let line = super::commands::craft_make(&mut camp, &mut w, uuid, &item, amount.min(ui::recipe_tree::MAX_AMOUNT));
        drop(w);
        state.camps[i] = camp;
        state.dirty = true;
        Some(line)
    });
    if let Some(line) = line {
        let _ = player.tell(host, line);
    }
}

fn set_revival_mark(host: &mut dyn ServerHost, uuid: u128, camp_id: &CampKey, corpse: u32, pos: crate::core::Pos, mark: bool) {
    let Some(level) = host.level(DIMENSION) else { return };
    with_state(|state| {
        let Some(i) = state.camps.iter().position(|c| c.owner == camp_id.0 && c.name == camp_id.1) else { return };
        let mut camp = std::mem::replace(&mut state.camps[i], crate::core::camp::Camp::new(0, "", [0, 0, 0]));
        let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        let w = world::SunriseWorld { traversal: Default::default(), host: RefCell::new(&mut *host), level, entities: HashMap::new(), cargo: &mut state.cargo, known: RefCell::new(&mut state.creatures), uuids: HashMap::new(), hands: None, time, night: false, power: None };
        if screens::set_revival_mark(&mut camp, uuid, corpse, pos, mark, &w) { state.dirty = true; }
        state.camps[i] = camp;
    });
}

pub fn start_placement(host: &mut dyn ServerHost, player: PlayerRef, camp_id: CampKey, entry: &crate::core::build_menu::Entry) {
    if !entry.palette_pickable() { return; }
    super::deconstruct::cancel_for_player(host, player);
    if let crate::core::build_menu::EntryTarget::Zone(kind) = entry.target {
        with_state(|s| s.build_selections.clear(player.uuid()));
        super::zone_tool::start_draw(host, player, camp_id, kind);
        return;
    }
    super::zone_tool::cancel_for(host, player);
    let sel = crate::core::build_menu::BuildSelection {
        camp: camp_id.clone(),
        entry_id: entry.id.clone(),
        target: entry.target.clone(),
    };
    with_state(|s| s.build_selections.select(player.uuid(), sel));
    super::placement::begin(host, player, &camp_id, entry);
}

fn handle_zone_mode(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: CampKey, screen: Screen, rename: bool) -> bool {
    let allowed = with_state(|s| {
        let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        Some(camp.admits(uuid) && camp.can(uuid, crate::core::permissions::Action::ManageHuts))
    }) == Some(true);
    if !allowed {
        go_next(host, player, uuid, camp_id, screen, Some(screen), 0);
        return false;
    }
    with_state(|s| s.build_selections.clear(uuid));
    super::deconstruct::cancel_for_player(host, player);
    if rename { super::zone_tool::start_rename(host, player, camp_id.clone()); }
    else { super::zone_tool::start_remove(host, player, camp_id.clone()); }
    go_next(host, player, uuid, camp_id, screen, None, 0);
    true
}

/// A press in the areas windows; what can't be done is told to the player.
fn handle_area(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: CampKey, screen: Screen, act: &crate::core::areas::AreaClick, id: Id) -> bool {
    use crate::core::areas::AreaClick;
    let done = with_state(|s| {
        let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        if refusal(camp, uuid, screen, &Click::Area(act.clone())).is_some() {
            return None;
        }
        let done = camp.click_area(act, id.right);
        s.dirty |= done.is_ok();
        Some(done)
    });
    let Some(done) = done else {
        go_next(host, player, uuid, camp_id, screen, Some(screen), id.scroll);
        return false;
    };
    if let AreaClick::Paint { .. } | AreaClick::Rename { .. } = act {
        with_state(|s| s.build_selections.clear(uuid));
        super::deconstruct::cancel_for_player(host, player);
        // The window is shut first: the naming screen opens in its place.
        go_next(host, player, uuid, camp_id.clone(), screen, None, 0);
        match *act {
            AreaClick::Paint { target, erase } => super::zone_tool::start_paint(host, player, camp_id, target, erase),
            AreaClick::Rename { id } => super::zone_tool::start_name_area(host, player, camp_id, id),
            _ => {}
        }
        return true;
    }
    let next = match done {
        Ok(next) => next.unwrap_or(screen),
        Err(why) => {
            let _ = player.tell(host, super::lang::text(&why));
            screen
        }
    };
    go_next(host, player, uuid, camp_id, screen, Some(next), id.scroll);
    true
}

pub fn selected_build(player: u128) -> Option<crate::core::build_menu::BuildSelection> {
    with_state(|s| s.build_selections.get(player).cloned())
}

pub fn clear_selected_build(player: u128) {
    with_state(|s| s.build_selections.clear(player));
}

fn handle_build_select(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: CampKey, screen: Screen, entry_id: &str) -> bool {
    let entry = with_state(|s| {
        let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        selectable_entry(camp, uuid, entry_id)
    });
    let Some(entry) = entry else {
        go_next(host, player, uuid, camp_id, screen, Some(screen), 0);
        return false;
    };
    start_placement(host, player, camp_id.clone(), &entry);
    go_next(host, player, uuid, camp_id, screen, None, 0);
    true
}

pub(super) fn selectable_entry(camp: &crate::core::camp::Camp, uuid: u128, entry_id: &str) -> Option<crate::core::build_menu::Entry> {
    if !camp.admits(uuid) || !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
        return None;
    }
    let found = crate::core::build_menu::find_entry(camp, entry_id, |id| camp.rt.mods.iter().any(|m| m == id))?;
    (found.locked.is_none() && found.palette_pickable()).then_some(found)
}

fn handle_build_deconstruct(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: CampKey, screen: Screen) -> bool {
    let allowed = with_state(|s| {
        let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        Some(camp.admits(uuid) && camp.can(uuid, crate::core::permissions::Action::ManageHuts))
    }) == Some(true);
    if !allowed {
        go_next(host, player, uuid, camp_id, screen, Some(screen), 0);
        return false;
    }
    super::zone_tool::cancel_for(host, player);
    super::deconstruct::begin(host, player, &camp_id);
    go_next(host, player, uuid, camp_id, screen, None, 0);
    true
}

// FACTIONS-EVO U1 (begin)
// W1-abandoned: a colony made or taken over shows its town hall; otherwise the window closes.
fn handle_reactivate_create(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, pos: crate::core::Pos) -> bool {
    let made = reactivate(host, player, uuid, pos);
    let camp = made.then(|| with_state(|s| s.camps.iter().find(|c| c.hall == Some(pos)).map(|c| (c.owner, c.name.clone())))).flatten();
    let next = camp.is_some().then_some(Screen::Camp);
    go_next(host, player, uuid, camp.unwrap_or_else(no_camp), Screen::Reactivate { pos }, next, 0);
    made
}

/// Whether a colony was made or taken over at `pos`; the player is told why not.
fn reactivate(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, pos: crate::core::Pos) -> bool {
    let level = player.level(&*host);
    if level.is_none() || level != host.level(DIMENSION) {
        let _ = player.tell(host, tr!("message.foundry_settlements.found_overworld_only", "Camps can only be founded in the overworld for now."));
        return false;
    }
    let Some(level) = level else { return false };
    let player_name = host.players().profile_by_uuid(uuid).map(|p| p.name.to_owned()).unwrap_or_else(|| "Settler".to_owned());
    let takeover = with_state(|s| {
        let idx = s.camps.iter().position(|c| c.hall == Some(pos) && c.fully_abandoned)?;
        let res = crate::core::abandon::takeover(&mut s.camps, idx, uuid, &player_name, &s.rules);
        if res.is_ok() {
            super::townhall::refresh(&s.camps);
            s.dirty = true;
        }
        Some(res)
    });
    if let Some(res) = takeover {
        let (msg, taken) = match res {
            Ok(msg) => (msg, true),
            Err(why) => (why, false),
        };
        let _ = player.tell(host, super::lang::text(&msg));
        return taken;
    }
    if let Some(holder) = super::discovery::hall_inhabited_owner(&*host, level, pos) {
        let _ = player.tell(host, tr!("message.foundry_settlements.hall_inhabited", "%s lives here.", holder));
        return false;
    }
    let tags = biome_tags_at(&*host, level, pos);
    let (name, _) = crate::core::abandon::reactivate_proposal(pos, &tags, None);
    super::townhall::found_named(host, uuid, level, pos, Some(name))
}

fn biome_tags_at(host: &dyn Host, level: LevelRef, pos: crate::core::Pos) -> Vec<&'static str> {
    let Some(here) = level.biome_at(host, pos) else { return Vec::new() };
    let Ok(registry) = Identifier::parse("minecraft:worldgen/biome") else { return Vec::new() };
    crate::core::abandon::known_biome_tags()
        .into_iter()
        .filter(|tag| {
            let Ok(id) = Identifier::parse(tag) else { return false };
            matches!(host.tags().registry_tag(&registry, &id), TagMembers::Members(m) if m.iter().any(|b| b.as_str() == here))
        })
        .collect()
}

fn handle_faction_gift(host: &mut dyn ServerHost, player: PlayerRef, uuid: u128, camp_id: CampKey, screen: Screen, faction: u8, scroll: u16) {
    if is_campless(&camp_id) {
        return;
    }
    let check = with_state(|s| {
        let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        if !camp.admits(uuid) || !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
            return None;
        }
        let f = camp.factions.get(faction)?;
        Some((f.name.clone(), f.locked()))
    });
    let Some((fname, locked)) = check else { return };
    if locked {
        let _ = player.tell(host, tr!("message.foundry_settlements.faction_locked", "%s never changes its mind.", fname));
        go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
        return;
    }
    let h: &dyn Host = &*host;
    let stack = player.with_inventory(h, |view| {
        view.iter()
            .filter(|(slot, _)| *slot <= 40)
            .find_map(|(slot, v)| {
                let id = v.item().id(h)?;
                (id == crate::core::silver::SILVER && v.count() > 0).then(|| (slot, v.count()))
            })
    }).flatten();
    let Some((slot, count)) = stack else {
        let _ = player.tell(host, tr!("message.foundry_settlements.gift_no_emeralds", "You have no silver to send."));
        go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
        return;
    };
    if player.set_inventory_slot(host, slot, None).is_err() {
        return;
    }
    let now = host.level(DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let points = with_state(|s| {
        let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        let pts = camp.factions.gift(faction, count, now);
        s.dirty = true;
        Some(pts)
    });
    if let Some(points) = points {
        let _ = player.tell(host, crate::trx!("message.foundry_settlements.gift_sent", "%s took your gift: %s goodwill.", super::lang::lit(fname), super::lang::text(&crate::core::line::signed(&format!("{points:+.1}")))));
    }
    go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
}
// FACTIONS-EVO U1 (end)

fn handle_gear_slot(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    uuid: u128,
    camp_id: CampKey,
    screen: Screen,
    colonist: crate::core::ColonistId,
    slot: crate::core::Slot,
    scroll: u16,
) {
    if is_campless(&camp_id) {
        return;
    }
    let target = with_state(|s| {
        let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        if !camp.admits(uuid) || !camp.can(uuid, crate::core::permissions::Action::ManageHuts) {
            return None;
        }
        let c = camp.colonists.iter().find(|c| c.id == colonist)?;
        Some((c.uuid, c.name.clone()))
    });
    let Some((colonist_uuid, colonist_name)) = target else { return };
    let living = host
        .level(DIMENSION)
        .and_then(|level| level.entity_by_uuid(&*host, EntityUuid(colonist_uuid)))
        .and_then(|e| host.living(e));
    let Some(living) = living else {
        let _ = player.tell(host, tr!("message.foundry_settlements.gear_too_far", "%s is too far away.", colonist_name));
        go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
        return;
    };
    let eq_slot = world::slot_of(slot);
    let worn = living.with_equipment(&*host, eq_slot, |v| v.project()).flatten();
    if let Some(stack) = worn {
        if matches!(living.set_equipment(host, eq_slot, None), Ok(true)) {
            if slot == crate::core::Slot::MainHand {
                with_state(|s| {
                    if let Some(cargo) = s.cargo.get_mut(&colonist_uuid) {
                        cargo.hand = None;
                    }
                    s.dirty = true;
                });
            }
            if let Ok(Some(rest)) = player.give_stack(host, stack) {
                let _ = player.drop_stack(host, rest, false);
            }
        }
        go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
        return;
    }
    let selected = player.selected_slot(&*host).map(|s| s as u32);
    let h: &dyn Host = &*host;
    let found = player
        .with_inventory(h, |inv| {
            let mut order: Vec<u32> = Vec::with_capacity(38);
            if let Some(sel) = selected {
                order.push(sel);
            }
            for s in 0..=35 {
                if Some(s) != selected {
                    order.push(s);
                }
            }
            order.push(40);
            order.into_iter().find_map(|inv_slot| {
                let stack = inv.get(inv_slot)?.project()?;
                if stack.count() == 0 {
                    return None;
                }
                let id = stack.item().id(h)?;
                (crate::core::camp::gear_matches(slot, id) || (slot == crate::core::Slot::MainHand && super::weapon_stats::registered_melee_rank(h, &stack).is_some())).then_some((inv_slot, stack))
            })
        })
        .flatten();
    let Some((inv_slot, mut stack)) = found else {
        let _ = player.tell(host, tr!("message.foundry_settlements.gear_none_in_inv", "No matching gear in your inventory."));
        go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
        return;
    };
    let count = stack.count();
    let mut one = stack.clone();
    if count > 1 && one.set_count(1).is_err() {
        return;
    }
    let taken = if count <= 1 {
        player.set_inventory_slot(host, inv_slot, None).is_ok()
    } else if stack.set_count(count - 1).is_ok() {
        player.set_inventory_slot(host, inv_slot, Some(stack)).is_ok()
    } else {
        false
    };
    if !taken {
        return;
    }
    if matches!(living.set_equipment(host, eq_slot, Some(one.clone())), Ok(true)) {
        if slot == crate::core::Slot::MainHand {
            with_state(|s| {
                s.cargo.entry(colonist_uuid).or_default().hand = Some(one);
                s.dirty = true;
            });
        }
    } else if let Ok(Some(rest)) = player.give_stack(host, one) {
        let _ = player.drop_stack(host, rest, false);
    }
    go_next(host, player, uuid, camp_id, screen, Some(screen), scroll);
}

/// `/foundry debug press`: presses the `nth` button named `name` of `uuid`'s open window, as a real press would.
/// `None`: no such button, nothing sent; `Some(false)`: sent, the server refused it.
pub(crate) fn debug_press(host: &mut dyn ServerHost, uuid: u128, find: impl FnOnce(&[Click]) -> Option<u16>) -> Option<bool> {
    let id = with_state(|s| {
        let shown = &s.screens.get(&uuid)?.shown;
        let (Shown::Window(targets) | Shown::CargoWindow(targets, _) | Shown::Seller(targets, _)) = shown;
        let row = find(&targets.rows)?;
        Some(press_id(shown, row))
    })?;
    Some(id.is_some_and(|id| window_button(host, uuid, id.encode())))
}

/// The id a real press of the `at`th place ([`ui::paper::placed`]) carries in this window: sheets, paper windows
/// and pack offers differ.
fn press_id(shown: &Shown, at: u16) -> Option<Id> {
    use ui::ids::Act;
    let (Shown::Window(targets) | Shown::CargoWindow(targets, _) | Shown::Seller(targets, _)) = shown;
    let (row, cell, click) = ui::paper::placed(&targets.rows).nth(usize::from(at)).filter(|(_, _, c)| **c != Click::Nothing)?;
    if let Some(cell) = cell {
        return u16::try_from(row * ui::paper::MAX_OPTIONS + cell).ok().map(|row| Id::new(Act::Cell, row));
    }
    let row = u16::try_from(row).ok()?;
    if let (Shown::CargoWindow(_, base), Click::CargoDrop { .. }) = (shown, click) {
        let offer = base.checked_add(u32::from(row))?;
        return Some(Id::new(Act::CargoOffer, (offer & 0xfff) as u16).with_scroll((offer >> 12) as u16));
    }
    [Act::PaperRow, Act::SheetRow, Act::FactionSelect, Act::BatterySlot]
        .into_iter()
        .map(|act| Id::new(act, row))
        .find(|&id| ui::build::resolve(targets, id).as_ref() == Some(click))
}

/// The place ([`ui::paper::placed`]) of the `nth` click whose variant, or the variant it wraps, is `name`.
pub(crate) fn named_row(clicks: &[Click], name: &str, nth: usize) -> Option<u16> {
    let is_named = |click: &Click| {
        let text = format!("{click:?}");
        let mut words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
        words.next() == Some(name) || (text.contains('(') && words.next() == Some(name))
    };
    let at = ui::paper::placed(clicks).enumerate().filter(|(_, (_, _, click))| is_named(click)).nth(nth)?.0;
    u16::try_from(at).ok()
}

/// The click a button id stands for in the window `uuid` has open (`None`: they have none, or the id isn't one of its).
pub(crate) fn window_click(s: &State, uuid: u128, id: Id) -> Option<(CampKey, Screen, Click)> {
    let open = s.screens.get(&uuid)?;
    let targets = match &open.shown { Shown::Window(targets) | Shown::CargoWindow(targets, _) | Shown::Seller(targets, _) => targets };
    let click = ui::build::resolve(targets, id)?;
    if matches!(click, Click::CargoDrop { .. }) { return None; }
    Some((open.camp.clone(), open.screen, click))
}

fn consume_cargo_offer(s: &mut State, viewer: u128, id: Id) -> Option<(CampKey, Screen, Click)> {
    let open = s.screens.get_mut(&viewer)?;
    if !ui::registry::tab_of_screen(open.screen).is_some_and(|t| t.id == ui::body::INVENTORY.id) { return None; }
    let Shown::CargoWindow(targets, base) = &mut open.shown else { return None };
    let offer = (u32::from(id.scroll) << 12) | u32::from(id.row);
    let row = usize::try_from(offer.checked_sub(*base)?).ok()?;
    let target = targets.rows.get_mut(row)?;
    if !matches!(target, Click::CargoDrop { .. }) { return None; }
    let mut click = std::mem::replace(target, Click::Nothing);
    if let Click::CargoDrop { hand_over, .. } = &mut click { *hand_over = id.right; }
    Some((open.camp.clone(), open.screen, click))
}

/// Whether a menu click may be handled now: not inside a host call made under the state's lock.
pub(crate) fn click_allowed() -> bool {
    !super::state::held()
}

/// The queued redraws; a research or ark window waits until the camp's tick has answered its clicks.
pub(crate) fn take_redraws(s: &mut State) -> Vec<(u128, CampKey, Screen, u16)> {
    let (wait, ready): (Vec<_>, Vec<_>) = std::mem::take(&mut s.redraw).into_iter().partition(|(_, camp_id, screen, _)| {
        let ark = Some(*screen) == crate::core::ui::ark::screen();
        (ark || *screen == Screen::Research)
            && s.camps.iter().any(|c| c.owner == camp_id.0 && c.name == camp_id.1 && if ark { !c.rt.endgame.asks.is_empty() } else { !c.research.requests.is_empty() })
    });
    s.redraw = wait;
    ready
}

/// Draws the screens clicks asked for (called each server tick, outside any click).
pub fn flush(host: &mut dyn ServerHost, time: u64) {
    // A redraw's window has its number only once the engine has put it in place, a tick later.
    let unnumbered: Vec<u128> = with_state(|s| s.screens.iter().filter(|(_, open)| open.window.is_none()).map(|(uuid, _)| *uuid).collect());
    for uuid in unnumbered {
        closed_unnamed(&*host, uuid);
    }
    let mut queued = with_state(take_redraws);
    if time % 40 == 0 {
        queued.extend(with_state(|s| s.screens.iter().filter_map(|(&uuid, open)| {
            matches!(open.screen, Screen::BatteryBuffer { .. }).then(|| (uuid, open.camp.clone(), open.screen, 0))
        }).collect::<Vec<_>>()));
    }
    let mut todo = Vec::with_capacity(queued.len());
    for entry in queued {
        todo.retain(|other| *other != entry);
        todo.push(entry);
    }
    let mut redrawn = Vec::with_capacity(todo.len());
    for (uuid, camp_id, screen, scroll) in todo {
        let Some(player) = host.player(uuid) else { continue };
        let window = window_of(&*host, uuid);
        if !with_state(|s| still_wanted(s, uuid, screen, window)) {
            continue;
        }
        redrawn.push(uuid);
        if let Err(e) = show(host, player, camp_id.clone(), screen, MenuReplace::InPlace, scroll) {
            if matches!(screen, Screen::BatteryBuffer { .. }) {
                go_next(host, player, uuid, camp_id, screen, None, 0);
            }
            super::state::trace(format!("redraw failed: {e:?}"));
        }
    }
    let due: Vec<(u128, CampKey, u16)> = with_state(|s| {
        s.screens
            .iter()
            .filter(|(uuid, open)| open.screen == Screen::Activity && !redrawn.contains(uuid))
            .filter_map(|(&uuid, open)| {
                let (last, scroll) = activity_cache(|m| m.get(&uuid).map(|(t, sc, _)| (*t, *sc)))?;
                (time.saturating_sub(last) >= ACTIVITY_REFRESH_TICKS).then(|| (uuid, open.camp.clone(), scroll))
            })
            .collect()
    });
    for (uuid, camp_id, scroll) in due {
        let Some(player) = host.player(uuid) else { continue };
        let viewer_pos = player.body(&*host).and_then(|b| b.entity().position(&*host)).map(crate::core::camp::block_of);
        let built = with_camp(host, &camp_id, Screen::Activity, uuid, viewer_pos, |camp, live| ui::build::view(camp, Screen::Activity, uuid, live, scroll));
        let Some((view, targets)) = built else { continue };
        let bytes = view.encode();
        let changed = activity_cache(|m| match m.get_mut(&uuid) {
            Some((last, _, prev)) => {
                *last = time;
                if *prev != bytes {
                    *prev = bytes.clone();
                    true
                } else {
                    false
                }
            }
            None => false,
        });
        if changed {
            if let Ok(Some(menu)) = window::open(host, player, &view, MenuReplace::InPlace) {
                let window = menu.container_id(&*host);
                with_state(|s| {
                    s.screens.insert(uuid, Open { camp: camp_id, screen: Screen::Activity, shown: Shown::Window(targets), window });
                });
            }
        }
    }
}

/// A player's menu closed: forget their screen (unless it was replaced by a newer one).
pub fn closed(host: &dyn Host, player: PlayerRef, menu: Option<MenuRef>) {
    let uuid = player.uuid();
    // Sunrise takes a menu away before it tells of its closing, so a real close names no window: a tick
    // later, what the player has open says whether their screen is gone.
    let Some(window) = menu.and_then(|m| m.container_id(host)) else {
        return super::state::defer(Deferred::ScreenClosed { player: uuid, window: None });
    };
    let _ = closed_core(uuid, Some(window));
}

/// The state half of [`closed`]. The close hook is fired synchronously by `close_container` and by an
/// opening that replaces a menu; where the state is held, forgetting waits for the next tick (`false`).
pub(crate) fn closed_core(uuid: u128, window: Option<i32>) -> bool {
    let done = try_with_state(|s| named_close(s, uuid, window));
    match done {
        Some(true) => {}
        // The screen's own window number isn't known yet: what is open a tick later says.
        Some(false) => super::state::defer(Deferred::ScreenClosed { player: uuid, window: None }),
        None => super::state::defer(Deferred::ScreenClosed { player: uuid, window }),
    }
    done == Some(true)
}

/// Forgets the screen if the closed window is the one it is in: a redraw closes the old window after the new one
/// is recorded, and that close must not forget the new screen. False when the screen's window isn't known.
fn named_close(s: &mut State, uuid: u128, window: Option<i32>) -> bool {
    match s.screens.get(&uuid).map(|open| open.window) {
        Some(None) => return false,
        Some(shown) if shown == window => forget(s, uuid),
        _ => {}
    }
    true
}

/// The window the player has open now.
fn window_of(host: &dyn ServerHost, uuid: u128) -> Option<i32> {
    host.player(uuid).and_then(|p| p.container_menu(host)).and_then(|m| m.container_id(host))
}

/// Whether a queued redraw still has its window; one the player closed stays closed, also when its close never reached the mod.
fn still_wanted(s: &mut State, uuid: u128, screen: Screen, open_now: Option<i32>) -> bool {
    unnamed_close(s, uuid, open_now);
    s.screens.get(&uuid).is_some_and(|o| !matches!(screen, Screen::Seller { .. } | Screen::BatteryBuffer { .. }) || o.screen == screen)
}

/// A close that named no window, a tick after it.
pub(crate) fn closed_unnamed(host: &dyn ServerHost, uuid: u128) {
    let open_now = window_of(host, uuid);
    with_state(|s| unnamed_close(s, uuid, open_now));
}

/// The screen goes unless its window is still the open one (it was a redraw's old window that closed). One whose
/// window isn't known yet takes the open one, and goes when the player has only their inventory left.
fn unnamed_close(s: &mut State, uuid: u128, open_now: Option<i32>) {
    let Some(open) = s.screens.get_mut(&uuid) else { return };
    match (open_now.filter(|&now| now != 0), open.window) {
        (Some(now), None) => open.window = Some(now),
        (Some(now), Some(shown)) if now == shown => {}
        _ => forget(s, uuid),
    }
}

/// A new window starts at the list of expedition reports, not on the one read before: the close event does not
/// reach the mod on every close. Only a player's own request opens a window anew; a redraw is in place.
fn opening_window(s: &mut State, uuid: u128, replace: &MenuReplace) {
    if matches!(replace, MenuReplace::CloseFirst) {
        for camp in &mut s.camps {
            camp.caravan_report.remove(&uuid);
        }
    }
}

fn forget(s: &mut State, uuid: u128) {
    s.screens.remove(&uuid);
    activity_cache(|m| m.remove(&uuid));
    // A report stays open no longer than its window.
    for camp in &mut s.camps {
        camp.caravan_report.remove(&uuid);
    }
}

pub fn register(r: &mut dyn Registrar) {
    window::register(r);
}

/// The server's half of the drawn windows: who may press what, on the real state.
#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn a_debug_press_finds_a_button_by_its_name() {
        let clicks = [Click::Nothing, Click::ZoneRemoveMode, Click::ButcherBill { limit: false }, Click::ButcherBill { limit: true }, Click::Animal(crate::core::animals::AnimalClick::Slaughter { uuid: 3 })];
        assert_eq!(named_row(&clicks, "ZoneRemoveMode", 0), Some(1));
        assert_eq!(named_row(&clicks, "ButcherBill", 1), Some(3));
        assert_eq!(named_row(&clicks, "Slaughter", 0), Some(4));
        assert_eq!(named_row(&clicks, "ButcherBill", 2), None);
        assert_eq!(named_row(&clicks, "limit", 0), None);
    }
    #[test]
    fn a_debug_press_sends_the_act_every_window_takes() {
        use crate::core::body::{Kind, Side};
        use crate::core::surgery::PartRef;
        use crate::core::ui::recipe_tree::RecipeRef;
        let click = Click::ButcherBill { limit: true };
        let colonist = crate::core::ColonistId(1);
        let part = PartRef { kind: Kind::Arm, side: Side::Left, index: 0 };
        let sheets = [
            Screen::Stock, Screen::StockStorage(0), Screen::Orders, Screen::Trade, Screen::Operations(colonist), Screen::OperationPart(colonist, part),
            Screen::Bench, Screen::Bills(None), Screen::BillAdd(crate::core::bills::Bench::Cook), Screen::Bill(1), Screen::Tonics, Screen::TonicPolicy(1), Screen::TonicRule(1, crate::core::tonics::Tonic::Feverbane), Screen::Areas, Screen::Area(1), Screen::Butcher([0, 64, 0]), Screen::Activity, Screen::Infestation, Screen::Corpse(1), Screen::Memorials,
            Screen::CraftPermissions, Screen::MakeList(None), Screen::Recipe(RecipeRef::Request(1)), Screen::Seller { mob: 1 },
        ];
        assert!(sheets.iter().all(|&screen| ui::sheet::is_sheet(screen)));
        let others = [Screen::Hut(1), Screen::Colonist(colonist), Screen::Build(0), Screen::Animals(0), Screen::Golems, Screen::Asks, Screen::Caravans, Screen::BatteryBuffer { pos: [0, 64, 0] }];
        for screen in sheets.into_iter().chain(others) {
            let targets = ui::paper::targets(screen, vec![Click::Nothing, click.clone()]);
            let shown = Shown::Window(targets.clone());
            let id = press_id(&shown, 1).unwrap_or_else(|| panic!("no act for {screen:?}"));
            assert_eq!(ui::build::resolve(&targets, id), Some(click.clone()), "{screen:?}");
            assert!(press_id(&shown, 0).is_none(), "{screen:?}");
        }
        let drop = Click::CargoDrop { id: colonist, slot: 0, snapshot: vec![1], hand_over: false };
        let base = 5007;
        let shown = Shown::CargoWindow(ui::paper::targets(Screen::Colonist(colonist), vec![drop]), base);
        let id = press_id(&shown, 0).unwrap();
        assert_eq!((id.act, (u32::from(id.scroll) << 12) | u32::from(id.row)), (ui::ids::Act::CargoOffer, base));
    }
    use crate::core::permissions::Rank;
    use crate::core::prison::Order;
    use crate::core::ui::build::{self, view};
    use crate::core::ui::ids::{Act, Id};
    use crate::core::ui::tests::camp;
    use crate::core::ui::view::Body;

    #[test]
    fn cargo_offer_is_one_use_and_bound_to_the_drawn_view() {
        let viewer = 11;
        let colonist = crate::core::ColonistId(7);
        let screen = Screen::ColonistTab(colonist, ui::registry::slot(&ui::body::INVENTORY));
        let click = Click::CargoDrop { id: colonist, slot: 0, snapshot: vec![1, 2], hand_over: false };
        let mut state = State::default();
        let first = cargo_drop::allocate_offers(1).unwrap();
        let offer = |base: u32| Id::new(Act::CargoOffer, (base & 0xfff) as u16).with_scroll((base >> 12) as u16);
        state.screens.insert(viewer, Open { camp: (1, "camp".into()), screen, shown: Shown::CargoWindow(ui::paper::targets(screen, vec![click.clone()]), first), window: Some(1) });
        assert!(consume_cargo_offer(&mut state, viewer + 1, offer(first)).is_none());
        assert_eq!(consume_cargo_offer(&mut state, viewer, offer(first)).unwrap().2, click);
        assert!(consume_cargo_offer(&mut state, viewer, offer(first)).is_none());
        let fresh = cargo_drop::allocate_offers(1).unwrap();
        state.screens.insert(viewer, Open { camp: (1, "camp".into()), screen, shown: Shown::CargoWindow(ui::paper::targets(screen, vec![click.clone()]), fresh), window: Some(2) });
        assert!(consume_cargo_offer(&mut state, viewer, offer(first)).is_none());
        assert!(window_click(&state, viewer, Id::new(Act::PaperRow, 0)).is_none());
        assert_eq!(consume_cargo_offer(&mut state, viewer, offer(fresh)).unwrap().2, click);
        let handed = cargo_drop::allocate_offers(1).unwrap();
        state.screens.insert(viewer, Open { camp: (1, "camp".into()), screen, shown: Shown::CargoWindow(ui::paper::targets(screen, vec![click.clone()]), handed), window: Some(3) });
        let right = consume_cargo_offer(&mut state, viewer, offer(handed).with_right(true)).unwrap().2;
        assert!(matches!(right, Click::CargoDrop { hand_over: true, .. }));
        assert!(consume_cargo_offer(&mut state, viewer, offer(handed)).is_none());
        state.screens.remove(&viewer);
        assert!(consume_cargo_offer(&mut state, viewer, offer(fresh)).is_none());
    }

    const FRIEND: u128 = 0xF41E7D;
    const STRANGER: u128 = 0x5712A;
    const NO_STYLE: &dyn Fn(&str, &str, u8) -> Option<crate::core::blueprint::Blueprint> = &|_, _, _| None;

    #[test]
    fn forged_vanilla_build_selection_is_rejected_without_weakening_permissions() {
        let c = camp();
        let vanilla = "block:minecraft:oak_planks";
        assert!(crate::core::build_menu::find_entry(&c, vanilla, |_| true).is_some());
        assert!(selectable_entry(&c, c.owner, vanilla).is_none());
        for block in [crate::core::blueprint::TIMBER_FRAME, crate::core::blueprint::SHINGLES] {
            let id = format!("block:{block}");
            assert!(crate::core::build_menu::find_entry(&c, &id, |_| true).is_some());
            assert!(selectable_entry(&c, c.owner, &id).is_none());
        }
        let zone = crate::core::build_menu::catalogue_for(&c).into_iter().find(|e| matches!(e.target, crate::core::build_menu::EntryTarget::Zone(_)) && e.locked.is_none()).unwrap();
        assert!(selectable_entry(&c, c.owner, &zone.id).is_some());
        assert!(selectable_entry(&c, STRANGER, &zone.id).is_none());
    }

    /// A state with the test camp and a prison window open for the owner, a Friend and a stranger.
    fn state() -> (State, CampKey, u128) {
        let mut c = camp();
        c.permissions.set_rank(FRIEND, Rank::Friend);
        let owner = c.owner;
        let key = (owner, c.name.clone());
        let mut s = State::default();
        for who in [owner, FRIEND, STRANGER] {
            let targets = view(&c, Screen::Prison, who, &Live::default(), 0).unwrap().1;
            s.screens.insert(who, Open { camp: key.clone(), screen: Screen::Prison, shown: Shown::Window(targets), window: Some(3) });
        }
        s.camps.push(c);
        (s, key, owner)
    }

    #[test]
    fn a_close_that_names_no_window_forgets_the_screen_unless_its_window_is_still_open() {
        let (mut s, _, owner) = state();
        s.camps[0].caravan_report.insert(owner, 1);
        unnamed_close(&mut s, owner, Some(3));
        assert!(s.screens.contains_key(&owner), "a redraw's old window closed");
        assert!(s.camps[0].caravan_report.contains_key(&owner));
        unnamed_close(&mut s, owner, Some(0));
        assert!(!s.screens.contains_key(&owner));
        assert!(!s.camps[0].caravan_report.contains_key(&owner));
        assert!(s.screens.contains_key(&FRIEND), "only their own screen");
    }

    #[test]
    fn a_redrawn_window_takes_its_number_a_tick_later_and_still_closes() {
        let (mut s, _, owner) = state();
        s.screens.get_mut(&owner).unwrap().window = None;
        // The replaced window's close may name any number: not forgotten on it, decided by what is open.
        assert!(!named_close(&mut s, owner, Some(3)));
        assert!(s.screens.contains_key(&owner));
        unnamed_close(&mut s, owner, Some(4));
        assert_eq!(s.screens[&owner].window, Some(4), "the window the redraw opened");
        assert!(named_close(&mut s, owner, Some(3)), "the old window");
        assert!(s.screens.contains_key(&owner));
        assert!(named_close(&mut s, owner, Some(4)));
        assert!(!s.screens.contains_key(&owner));
    }

    #[test]
    fn a_redraw_never_reopens_a_window_the_player_closed() {
        let (mut s, _, owner) = state();
        assert!(still_wanted(&mut s, owner, Screen::Prison, Some(3)), "still open");
        assert!(!still_wanted(&mut s, owner, Screen::Prison, Some(0)), "closed without a word");
        assert!(!s.screens.contains_key(&owner));
    }

    #[test]
    fn a_redrawn_window_closed_before_its_number_is_known_stays_closed() {
        let (mut s, _, owner) = state();
        s.screens.get_mut(&owner).unwrap().window = None;
        assert!(!named_close(&mut s, owner, Some(4)));
        unnamed_close(&mut s, owner, None);
        assert!(!s.screens.contains_key(&owner));
    }

    #[test]
    fn a_window_opened_in_a_transaction_still_changes_tabs() {
        let (mut s, _, owner) = state();
        s.screens.get_mut(&owner).unwrap().window = None;
        assert!(still_wanted(&mut s, owner, Screen::Activity, Some(3)), "its window is only not known yet");
        assert!(!still_wanted(&mut s, owner, Screen::Activity, Some(0)));
    }

    #[test]
    fn a_newly_opened_window_drops_the_open_report_and_a_redraw_keeps_it() {
        let (mut s, _, owner) = state();
        s.camps[0].caravan_report.insert(owner, 1);
        s.camps[0].caravan_report.insert(FRIEND, 1);
        opening_window(&mut s, owner, &MenuReplace::InPlace);
        assert!(s.camps[0].caravan_report.contains_key(&owner), "a page change in the window");
        opening_window(&mut s, owner, &MenuReplace::CloseFirst);
        assert!(!s.camps[0].caravan_report.contains_key(&owner));
        assert!(s.camps[0].caravan_report.contains_key(&FRIEND), "only their own report");
    }

    /// The order of the first prisoner, as the window shows it.
    fn order_of(s: &State, who: u128) -> u8 {
        match view(&s.camps[0], Screen::Prison, who, &Live::default(), 0).unwrap().0.body {
            Body::Prison(rows) => rows[0].order,
            _ => unreachable!(),
        }
    }

    /// The button id of "set the first prisoner's order to `order`".
    fn order_button(order: Order) -> Id {
        Id::new(Act::PrisonerOrder, Order::ALL.iter().position(|o| *o == order).unwrap() as u16)
    }

    fn press(s: &mut State, key: &CampKey, who: u128, id: Id) -> Option<Option<Screen>> {
        let (camp, screen, click) = window_click(s, who, id)?;
        assert_eq!(&camp, key);
        Some(run_click(s, who, key, screen, &click, id.right, NO_STYLE))
    }

    #[test]
    fn the_owner_presses_and_it_is_applied() {
        let (mut s, key, owner) = state();
        let before = order_of(&s, owner);
        let want = Order::ALL.into_iter().find(|o| Order::ALL.iter().position(|x| x == o).unwrap() as u8 != before).unwrap();
        assert_eq!(press(&mut s, &key, owner, order_button(want)), Some(Some(Screen::Prison)));
        assert_ne!(order_of(&s, owner), before);
        assert!(s.dirty);
    }

    #[test]
    fn a_member_or_friend_only_looks_at_the_areas() {
        use crate::core::areas::AreaClick;
        const MEMBER: u128 = 0x3E3B;
        let (mut s, key, owner) = state();
        s.camps[0].permissions.set_rank(MEMBER, Rank::Member);
        let (at, id) = (s.camps[0].center, s.camps[0].colonists[0].id);
        let yard = s.camps[0].area_add(Some("Yard")).unwrap();
        s.camps[0].area_paint(crate::core::areas::Target::Area(yard), at, at, false).unwrap();
        s.camps[0].area_safe(Some(yard)).unwrap();
        let before = s.camps[0].areas.clone();
        for who in [MEMBER, FRIEND, STRANGER] {
            for act in [AreaClick::Add, AreaClick::Panic, AreaClick::HomeAuto, AreaClick::Invert { id: yard }, AreaClick::Delete { id: yard }, AreaClick::Colonist { id }] {
                run_click(&mut s, who, &key, Screen::Areas, &Click::Area(act), false, NO_STYLE);
            }
            assert!(s.camps[0].areas == before && s.camps[0].colonists[0].area.is_none() && !s.dirty, "{who:x}");
        }
        assert_eq!(run_click(&mut s, MEMBER, &key, Screen::Orders, &Click::Open(Screen::Areas), false, NO_STYLE), Some(Screen::Areas));
        assert_eq!(run_click(&mut s, owner, &key, Screen::Areas, &Click::Area(AreaClick::Panic), false, NO_STYLE), Some(Screen::Areas));
        assert!(s.camps[0].areas.panic && s.dirty);
    }

    #[test]
    fn guest_medicine_default_clicks_are_checked_on_the_server_and_saved() {
        use crate::core::medical_policy::{MedGroup, MedicinePolicy};
        let (mut s, key, owner) = state();
        let click = Click::MedicineDefault { group: MedGroup::Guest };
        let before = s.camps[0].default_guest_med;
        for who in [FRIEND, STRANGER] {
            run_click(&mut s, who, &key, Screen::Orders, &click, false, NO_STYLE);
            assert_eq!(s.camps[0].default_guest_med, before, "{who:x}");
            assert!(!s.dirty, "{who:x}");
        }
        assert_eq!(run_click(&mut s, owner, &key, Screen::Orders, &click, false, NO_STYLE), Some(Screen::Orders));
        assert_eq!(s.camps[0].default_guest_med, before.next());
        assert!(s.dirty);
        let saved = serde_json::to_string(&s.camps[0]).unwrap();
        let loaded: crate::core::camp::Camp = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.default_guest_med, before.next());
        assert_ne!(loaded.default_guest_med, MedicinePolicy::Smart);
    }

    #[test]
    fn screen_draft_tracking_reports_only_real_changes() {
        let (mut s, key, owner) = state();
        let colonist = &mut s.camps[0].colonists[0];
        colonist.drafted = true;
        let actor = colonist.uuid;
        let click = Click::Draft { id: colonist.id, on: false };
        let (_, changed) = run_click_tracking_draft(&mut s, STRANGER, &key, Screen::Camp, &click, false, NO_STYLE);
        assert_eq!(changed, None);
        let (_, changed) = run_click_tracking_draft(&mut s, owner, &key, Screen::Camp, &click, false, NO_STYLE);
        assert_eq!(changed, Some(actor));
        let (_, changed) = run_click_tracking_draft(&mut s, owner, &key, Screen::Camp, &click, false, NO_STYLE);
        assert_eq!(changed, None);
    }

    #[test]
    fn a_friend_may_look_but_a_manage_press_changes_nothing() {
        let (mut s, key, _) = state();
        let before = order_of(&s, FRIEND);
        let want = Order::ALL.into_iter().find(|o| Order::ALL.iter().position(|x| x == o).unwrap() as u8 != before).unwrap();
        // Admitted, but the rank lacks MANAGE_HUTS: the window stays as it is and nothing is applied.
        assert_eq!(press(&mut s, &key, FRIEND, order_button(want)), Some(Some(Screen::Prison)));
        assert_eq!(order_of(&s, FRIEND), before);
        assert!(!s.dirty);
        // Looking is allowed: a tab or a Back press is not gated.
        assert_eq!(press(&mut s, &key, FRIEND, Id::new(Act::Back, 0)), Some(Some(Screen::Camp)));
    }

    #[test]
    fn a_stranger_is_denied_even_with_a_window_open_on_their_side() {
        let (mut s, key, _) = state();
        let before = order_of(&s, STRANGER);
        let want = Order::ALL.into_iter().find(|o| Order::ALL.iter().position(|x| x == o).unwrap() as u8 != before).unwrap();
        // Not admitted: no click, no next screen.
        assert_eq!(press(&mut s, &key, STRANGER, order_button(want)), Some(None));
        assert_eq!(order_of(&s, STRANGER), before);
        assert!(!s.dirty);
    }

    #[test]
    fn a_press_without_an_open_window_or_with_a_foreign_id_does_nothing() {
        let (s, key, owner) = state();
        // A player with no window.
        assert!(window_click(&s, 0xDEAD, Id::new(Act::Close, 0)).is_none());
        // An id the open window does not offer: another window's action, a row past the list, a tab past the rail.
        for id in [Id::new(Act::SheetTab, 99), Id::new(Act::PermToggle, 0), Id::new(Act::ArrestGuest, 0), Id::new(Act::PrisonerOrder, 4 * 9), Id::new(Act::PrisonerOps, 9), Id::new(Act::OpenCitizen, 0)] {
            assert!(window_click(&s, owner, id).is_none(), "{id:?}");
        }
        let _ = key;
    }

    #[test]
    fn a_press_while_the_state_is_held_is_refused() {
        // `window_button` bails out before touching anything when called inside a host call under the lock.
        assert!(click_allowed());
        let _ = with_state(|_| assert!(!click_allowed()));
        let _ = build::is_window(Screen::Prison);
    }

    // FACTIONS-EVO U1 (begin)
    #[test]
    fn campless_factions_window_switches_panes_and_closes() {
        let mut s = State::default();
        let roster = crate::core::diplomacy::Roster::new(7);
        let screen = Screen::Factions { faction: 0, pane: 0 };
        let (_, targets) = ui::factions::view_campless(&roster, &s.evolution.evolution, 0, 0, 0);
        let who = 0xCAFE;
        let key = no_camp();
        s.screens.insert(who, Open { camp: key.clone(), screen, shown: Shown::Window(targets), window: Some(1) });
        assert_eq!(press(&mut s, &key, who, Id::new(Act::FactionSelect, 2)), Some(Some(Screen::Factions { faction: 2, pane: 0 })));
        assert_eq!(press(&mut s, &key, who, Id::new(Act::FactionPane, 1)), Some(Some(Screen::Factions { faction: 0, pane: 1 })));
        assert_eq!(press(&mut s, &key, who, Id::new(Act::Close, 0)), Some(None));
        assert_eq!(press(&mut s, &key, who, Id::new(Act::Back, 0)), Some(None));
        assert!(!s.dirty);
    }

    #[test]
    fn factions_gift_needs_manage_huts() {
        assert_eq!(screens::click_needs(&Click::FactionGift { faction: 0 }), Some(crate::core::permissions::Action::ManageHuts));
    }
    // FACTIONS-EVO U1 (end)

    #[test]
    fn colonist_interact_target_finds_camp_and_id() {
        let (s, key, _) = state();
        let c = &s.camps[0].colonists[0];
        assert_eq!(colonist_interact_target(&s, c.uuid), Some((key, c.id)));
        assert_eq!(colonist_interact_target(&s, 0xDEAD_BEEF), None);
    }

    #[test]
    fn person_routing_uses_authoritative_identity_and_trader_camp() {
        use crate::core::traders::{Caravan, Kind};
        let mut first = camp();
        let mut second = crate::core::camp::Camp::new(8, "Second", [900, 64, 0]);
        first.trade.caravan = Some(Caravan { sky: false, uuid: 0xA001, kind: Kind::Bulk, name: "First trader".into(), faction: 0, arrived: 0, leaves: 100, purse: 0, offers: Vec::new(), captives: Vec::new(), spot: [0, 64, 0], edge: [0, 64, 0], departing: false, met: true, missing: 0, pack_animals: Vec::new() });
        second.trade.caravan = Some(Caravan { sky: false, uuid: 0xB001, kind: Kind::Bulk, name: "Second trader".into(), faction: 0, arrived: 0, leaves: 100, purse: 0, offers: Vec::new(), captives: Vec::new(), spot: [900, 64, 0], edge: [900, 64, 0], departing: false, met: true, missing: 0, pack_animals: Vec::new() });
        let first_key = (first.owner, first.name.clone());
        let second_key = (second.owner, second.name.clone());
        let mut s = State::default();
        s.camps.extend([first, second]);
        assert_eq!(person_interact_target(&s, 0xA001, s.camps[0].owner), Some((first_key.clone(), PersonRoute::Trade)));
        assert_eq!(person_interact_target(&s, 0xB001, s.camps[0].owner), Some((second_key, PersonRoute::Trade)));
        assert_eq!(person_interact_target(&s, 7_000, s.camps[0].owner), Some((first_key.clone(), PersonRoute::Card)));
        assert_eq!(person_interact_target(&s, 600, s.camps[0].owner), Some((first_key.clone(), PersonRoute::Card)));
        assert_eq!(person_interact_target(&s, 100, s.camps[0].owner).map(|(_, route)| route), Some(PersonRoute::Colonist(s.camps[0].colonists[0].id)));
        assert_eq!(person_interact_target(&s, 100, 0xDEAD), Some((first_key.clone(), PersonRoute::Card)));
        s.camps[0].trade.caravan.as_mut().unwrap().departing = true;
        assert_eq!(person_interact_target(&s, 0xA001, s.camps[0].owner), Some((first_key, PersonRoute::Card)));
        assert_eq!(person_interact_target(&s, 0xDEAD, s.camps[0].owner), None);
    }

    #[test]
    fn gear_slot_click_needs_manage_huts_and_matches_armour_and_weapons() {
        use crate::core::{Slot, camp::{gear_matches, keeps}};
        assert_eq!(
            screens::click_needs(&Click::GearSlot { id: crate::core::ColonistId(1), slot: Slot::Head }),
            Some(crate::core::permissions::Action::ManageHuts),
        );
        assert!(gear_matches(Slot::Head, "minecraft:iron_helmet"));
        assert!(!gear_matches(Slot::Head, "minecraft:iron_chestplate"));
        assert!(gear_matches(Slot::Chest, "minecraft:diamond_chestplate"));
        assert!(gear_matches(Slot::Legs, "minecraft:leather_leggings"));
        assert!(gear_matches(Slot::Feet, "minecraft:netherite_boots"));
        assert!(gear_matches(Slot::MainHand, "minecraft:iron_sword"));
        assert!(gear_matches(Slot::MainHand, "minecraft:bow"));
        assert!(gear_matches(Slot::MainHand, "minecraft:iron_axe"));
        assert!(!gear_matches(Slot::MainHand, "minecraft:iron_helmet"));
        // A player may put on what colonists never take themselves.
        assert!(gear_matches(Slot::Head, "minecraft:carved_pumpkin"));
        assert!(gear_matches(Slot::Head, "minecraft:wither_skeleton_skull"));
        assert!(gear_matches(Slot::Chest, "minecraft:elytra"));
        assert!(!gear_matches(Slot::Legs, "minecraft:carved_pumpkin"));
        assert!(keeps("minecraft:iron_sword", None, false));
        assert!(keeps("minecraft:bow", None, false));
        assert!(keeps("minecraft:iron_helmet", None, false));
    }
}
