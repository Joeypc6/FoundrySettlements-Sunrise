//! #682: the request kinds loaded from data, the per-tick pass, the notices and the answers of the paper window.

use crate::core::camp::Camp;
use crate::core::colonist_requests::def::{resource_to_id, Registry};
use crate::core::colonist_requests::run::{self, RequestError};
use crate::core::colonist_requests::ui::AskClick;
use crate::tr;
use mod_api::text::{TextClick, TextHover, TextStyle};
use mod_api::*;
use std::io::Read;
use std::sync::{Arc, Mutex};

static CACHE: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

/// Loads every `data/<ns>/foundry_requests/*.json` over the shipped defaults.
pub fn load(host: &dyn Host) -> Registry {
    let mut reg = Registry::shipped();
    for id in host.list_resources(PackType::ServerData, "foundry_requests", ".json") {
        let Some(request_id) = resource_to_id(id.namespace(), id.path()) else { continue };
        let mut text = String::new();
        let read = host.open_resource(PackType::ServerData, &id).ok().flatten().and_then(|mut r| r.read_to_string(&mut text).ok());
        if read.is_none() {
            log::warn!("foundry: could not read request resource {id}");
            continue;
        }
        if let Err(err) = reg.load_json(&request_id, &text) {
            log::warn!("foundry: skipped invalid request {err}");
        }
    }
    reg
}

pub fn get(host: &dyn Host) -> Arc<Registry> {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    Arc::clone(guard.get_or_insert_with(|| Arc::new(load(host))))
}

/// The loaded kinds, or the shipped ones before the first load (a click needs no host).
pub fn cached() -> Arc<Registry> {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    Arc::clone(guard.get_or_insert_with(|| Arc::new(Registry::shipped())))
}

pub fn reset() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn registry_for(camp: &Camp, base: &Registry) -> Registry {
    let mut reg = base.clone();
    for kind in camp
        .rt
        .asks
        .signals
        .iter()
        .map(|s| s.name.as_str())
        .chain(camp.asks.open.iter().map(|r| r.kind.as_str()))
        .chain(camp.asks.log.iter().map(|r| r.kind.as_str()))
    {
        if let Some(item) = crate::core::colonist_requests::def::craft_item(kind) {
            reg.add_craft_item(&item);
        }
    }
    reg
}

pub fn for_camp(host: &dyn Host, camp: &Camp) -> Arc<Registry> {
    Arc::new(registry_for(camp, &get(host)))
}

fn button(label: Text, command: &str, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    style.underlined = Some(true);
    style.click = Some(TextClick::RunCommand(command.into()));
    style.hover = Some(TextHover::Text(Box::new(Text::literal(command))));
    label.with_style(style)
}

pub fn error_text(err: &RequestError) -> Text {
    match err {
        RequestError::UnknownKind => tr!("message.foundry_settlements.ask_unknown", "No such request."),
        RequestError::NotAllowed => tr!("message.foundry_settlements.ask_denied", "You cannot answer requests in this colony."),
        RequestError::NoSuchOpen => tr!("message.foundry_settlements.ask_gone", "That request is no longer open."),
        RequestError::NoSuchAnswer => tr!("message.foundry_settlements.ask_no_answer", "That request has no such answer."),
        RequestError::NoAsker => tr!("message.foundry_settlements.ask_no_asker", "No colonist is there to ask."),
        RequestError::AlreadyOpen => tr!("message.foundry_settlements.ask_already_open", "That request is already open."),
        RequestError::NotAFood => tr!("message.foundry_settlements.ask_not_food", "That is not a food colonists eat."),
        RequestError::NothingToChange => tr!("message.foundry_settlements.ask_nothing_to_change", "That request was never answered."),
    }
}

/// One pass over the colony's requests; tells its managers about new ones.
pub(super) fn tick(host: &mut dyn ServerHost, camp: &mut Camp, now: u64) {
    let base = get(&*host);
    let reg = registry_for(camp, &base);
    run::tick(camp, &reg, now);
    for id in std::mem::take(&mut camp.rt.asks.notices) {
        let Some(open) = camp.asks.open.iter().find(|r| r.id == id) else { continue };
        let Some(def) = reg.get(&open.kind) else { continue };
        let mut args = vec![Text::literal(open.name.clone())];
        if !open.detail.is_empty() {
            args.push(super::lang::trt(&open.detail, &open.detail, Vec::new()));
        }
        let line = if let Some(ask) = &open.craft {
            super::craft_ask::question(ask, &open.name)
        } else {
            super::lang::trt(&def.file.text_key, &def.file.text_key, args)
        };
        super::tell(host, camp, || line.clone().append(Text::literal(" ")).append(button(tr!("message.foundry_settlements.ask_open", "[Answer]"), "/foundry menu asks", "green")));
    }
    for event in std::mem::take(&mut camp.rt.mine_staffing) {
        match event {
            crate::core::mine_ask::StaffingEvent::Hired { colonist, .. } => {
                super::tell(host, camp, || tr!("message.foundry_settlements.mine_hired", "%s is now working at the new mining site.", colonist.clone()));
            }
            crate::core::mine_ask::StaffingEvent::NeedsWorker { workplace } => {
                let cmd = format!("/foundry menu hut_{workplace}");
                super::tell(host, camp, || {
                    tr!("message.foundry_settlements.mine_needs_worker", "The mining site is ready, but nobody is free to work it. Who should mine here?")
                        .append(Text::literal(" "))
                        .append(button(tr!("message.foundry_settlements.mine_pick_worker", "[Choose worker]"), &cmd, "green"))
                });
            }
        }
    }
}

/// A press in the request window: resolves it with the loaded kinds and opens the Build window's mining choice when an answer asks for it.
pub(super) fn handle_click(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &super::screens::CampKey, click: &AskClick) -> Option<crate::core::screens::Screen> {
    let base = get(&*host);
    let uuid = player.uuid();
    let now = host.level(super::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let spot = super::state::with_state(|s| {
        let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        let reg = registry_for(camp, &base);
        let done = match click {
            AskClick::Answer { request, answer } => run::answer(camp, &reg, uuid, *request, answer, now),
            AskClick::Change { kind, answer } => run::change(camp, &reg, uuid, kind, answer, now),
            AskClick::EndDirection => crate::core::colonist_requests::direction::end_early(camp, uuid, now),
            AskClick::Food { item } => run::toggle_food(camp, uuid, item).map(drop),
        };
        if done.is_ok() {
            s.dirty = true;
        }
        s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?.rt.asks.mine_spot.take()
    });
    open_build(host, player, camp_id, uuid);
    if spot == Some(uuid) {
        super::state::with_state(|s| s.build_selections.clear(uuid));
        super::deconstruct::cancel_for_player(host, player);
        super::zone_tool::cancel_for(host, player);
        return Some(crate::core::screens::Screen::Build(crate::core::ui::build_window::MINING_SLOT));
    }
    None
}

/// Test aid: answers the open request of `kind` as a press in its window would; false when none took it.
pub(super) fn debug_answer(host: &mut dyn ServerHost, player: PlayerRef, kind: &str, answer: &str) -> bool {
    let uuid = player.uuid();
    let at = player.body(&*host).and_then(|b| b.entity().position(&*host));
    let found = super::state::with_state(|s| {
        let camp = &s.camps[super::camp_of(s, uuid, at)?];
        let request = camp.asks.open.iter().find(|r| r.kind == kind)?.id;
        Some(((camp.owner, camp.name.clone()), request))
    });
    let Some((camp_id, request)) = found else { return false };
    if let Some(screen) = handle_click(host, player, &camp_id, &AskClick::Answer { request, answer: answer.to_owned() }) {
        let _ = super::screens::open_in(host, player, camp_id.clone(), screen);
    }
    super::state::with_state(|s| s.camps.iter().filter(|c| c.owner == camp_id.0 && c.name == camp_id.1).all(|c| c.asks.open.iter().all(|r| r.id != request)))
}

/// Starts the build tool on the entry an answer named, and orders the upgrades it asked for.
fn open_build(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &super::screens::CampKey, uuid: u128) {
    let entry = super::state::with_state(|s| {
        let camp = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        let (who, id) = camp.rt.asks.build_spot.take()?;
        (who == uuid).then(|| super::screens::selectable_entry(camp, uuid, &id)).flatten()
    });
    if let Some(entry) = entry {
        super::screens::start_placement(host, player, camp_id.clone(), &entry);
    }
    order_upgrades(&*host, camp_id);
}

/// Orders the next level of every hut an answer asked to upgrade, in the style the hut was built in.
pub(super) fn order_upgrades(host: &dyn ServerHost, camp_id: &super::screens::CampKey) {
    super::state::with_state(|s| {
        let Some(camp) = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1) else { return };
        let mut ordered = false;
        for wp in std::mem::take(&mut camp.rt.asks.upgrades) {
            if crate::core::screens::hut_upgrade_gate(camp, wp).is_ok() {
                ordered |= camp.upgrade(wp, None, |style, work, level| super::buildings::styled(host, style, work, level)).is_ok();
            }
        }
        s.dirty |= ordered;
    });
}
