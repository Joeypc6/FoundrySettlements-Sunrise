use super::screens::CampKey;
use super::state::with_state;
use super::{lang, world, DIMENSION};
use crate::core::build_orders::{self, DeconstructError};
use crate::core::claims::Claim;
use crate::core::permissions::Action;
use crate::core::placement::CellState;
use crate::core::Pos;
use crate::{tr, trx};
use mod_api::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const NET_MODE: &str = "foundry_settlements:build_deconstruct_mode";
const NET_ACTION: &str = "foundry_settlements:build_deconstruct_action";
const REACH: f64 = 16.0;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct ModeSync {
    active: bool,
    colony: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum DeconstructAction {
    Click { at: Pos, keep: bool },
    Cancel,
}

static MODE_TO_CLIENT: OnceLock<ToClient<String>> = OnceLock::new();
static ACTION_TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();
static SERVER_ACTIVE: OnceLock<Mutex<HashMap<u128, CampKey>>> = OnceLock::new();
static CLIENT_COLONY: Mutex<Option<String>> = Mutex::new(None);
static SUPPRESS_PAUSE: AtomicBool = AtomicBool::new(false);

fn active_map() -> &'static Mutex<HashMap<u128, CampKey>> {
    SERVER_ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let mode = reg.play_to_client_typed::<String>(PayloadId(NET_MODE.into()), |json, _cx| {
        let sync: ModeSync = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let mut cur = CLIENT_COLONY.lock().unwrap_or_else(|e| e.into_inner());
        *cur = sync.active.then_some(sync.colony);
        Ok(())
    });
    let action = reg.play_to_server_typed::<String>(PayloadId(NET_ACTION.into()), |json, cx| {
        let act: DeconstructAction = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        handle_action(host, player, act);
        Ok(())
    });
    let _ = MODE_TO_CLIENT.set(mode);
    let _ = ACTION_TO_SERVER.set(action);
}

fn send_mode(host: &mut dyn ServerHost, player: PlayerRef, sync: &ModeSync) {
    if let (Some(token), Ok(json)) = (MODE_TO_CLIENT.get(), ::serde_json::to_string(sync)) {
        if let Err(e) = token.send(host, player, &json) {
            log::warn!("foundry: deconstruct mode packet wasn't sent: {e:?}");
        }
    }
}

pub fn begin(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &CampKey) {
    let uuid = player.uuid();
    with_state(|s| s.build_selections.clear(uuid));
    active_map().lock().unwrap_or_else(|e| e.into_inner()).insert(uuid, camp_id.clone());
    send_mode(host, player, &ModeSync { active: true, colony: camp_id.1.clone() });
}

pub fn cancel_for_player(host: &mut dyn ServerHost, player: PlayerRef) {
    if active_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&player.uuid()).is_some() {
        send_mode(host, player, &ModeSync::default());
    }
}

pub fn forget(uuid: u128) {
    active_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&uuid);
}

fn in_reach(host: &dyn ServerHost, player: PlayerRef, at: Pos) -> Option<LevelRef> {
    let level = player.level(host).filter(|&l| host.level(DIMENSION) == Some(l))?;
    let p = player.body(host)?.entity().position(host)?;
    let d = [p[0] - at[0] as f64 - 0.5, p[1] - at[1] as f64, p[2] - at[2] as f64 - 0.5];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= REACH * REACH).then_some(level)
}

fn handle_action(host: &mut dyn ServerHost, player: PlayerRef, action: DeconstructAction) {
    let uuid = player.uuid();
    match action {
        DeconstructAction::Cancel => {
            active_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&uuid);
            send_mode(host, player, &ModeSync::default());
        }
        DeconstructAction::Click { at, keep } => {
            let camp_id = active_map().lock().unwrap_or_else(|e| e.into_inner()).get(&uuid).cloned();
            let Some(camp_id) = camp_id else {
                send_mode(host, player, &ModeSync::default());
                return;
            };
            let Some(level) = in_reach(&*host, player, at) else {
                let _ = player.tell(host, tr!("message.foundry_settlements.deconstruct_too_far", "Too far away to deconstruct."));
                return;
            };
            let state = world::cell_state(host, level, at);
            let (block_id, is_container) = match state {
                CellState::Solid { id, container } => (id, container),
                _ => {
                    let _ = player.tell(host, lang::text(&DeconstructError::NotDeconstructable.line()));
                    return;
                }
            };
            let res = with_state(|s| {
                let Some(camp) = s.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1) else {
                    return Err(DeconstructError::OutsideClaim { colony: camp_id.1.clone() });
                };
                if !camp.admits(uuid) || !camp.can(uuid, Action::ManageHuts) {
                    return Err(DeconstructError::Protected);
                }
                let claim = Claim::of(camp);
                let id = build_orders::order_deconstruct(camp, &claim, at, &block_id, is_container)?;
                s.dirty = true;
                Ok(id)
            });
            match res {
                Ok(id) => {
                    let _ = player.tell(
                        host,
                        trx!(
                            "message.foundry_settlements.deconstruct_ordered",
                            "Deconstruct order #%s placed.",
                            Text::literal(id.to_string())
                        ),
                    );
                    if !keep {
                        active_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&uuid);
                        send_mode(host, player, &ModeSync::default());
                    }
                }
                Err(why) => {
                    let _ = player.tell(host, lang::text(&why.line()));
                }
            }
        }
    }
}

pub fn is_active() -> bool {
    CLIENT_COLONY.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn send_action(host: &mut dyn ClientHost, action: &DeconstructAction) {
    if let (Some(token), Ok(json)) = (ACTION_TO_SERVER.get(), ::serde_json::to_string(action)) {
        if let Err(e) = token.send(host, &json) {
            log::warn!("foundry: deconstruct action wasn't sent: {e:?}");
        }
    }
}

fn cancel_local(host: &mut dyn ClientHost) {
    *CLIENT_COLONY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    send_action(host, &DeconstructAction::Cancel);
}

pub fn interaction_key(host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
    if !is_active() || !host.playing() {
        return Flow::Continue;
    }
    match event.key {
        InteractionKey::Attack => {
            event.swing_hand = false;
            if event.attempt == InteractionAttempt::Press {
                if let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() {
                    let keep = host.modifiers().shift();
                    send_action(host, &DeconstructAction::Click { at: [pos.x, pos.y, pos.z], keep });
                }
            }
            Flow::Cancel
        }
        InteractionKey::Use => {
            event.swing_hand = false;
            if event.attempt == InteractionAttempt::Press && event.hand == Hand::Main {
                cancel_local(host);
            }
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

pub fn input_key(host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
    if is_active() && host.playing() && event.action == KeyAction::Press && event.key == "key.keyboard.escape" {
        SUPPRESS_PAUSE.store(true, Ordering::SeqCst);
        cancel_local(host);
    }
}

pub fn screen_opening() -> Option<ScreenOpening> {
    SUPPRESS_PAUSE.swap(false, Ordering::SeqCst).then_some(ScreenOpening::Cancel)
}

pub fn render_hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if !host.playing() {
        return;
    }
    let Some(colony) = CLIENT_COLONY.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    let hint = host
        .translate("hud.foundry_settlements.deconstruct_hint")
        .unwrap_or_else(|| "Deconstruct: click built prop or structure, Esc cancel".to_owned());
    let text = format!("{hint} ({colony})");
    let [w, h] = draw.size();
    let tw = draw.text_width(&text);
    let pad_x = 8.0;
    let bw = tw + pad_x * 2.0 + 3.0;
    let bh = 16.0;
    let x = ((w - bw) * 0.5).max(8.0);
    let y = (h - 56.0).max(8.0);
    draw.fill([x, y, bw, bh], 0xB818_1410);
    draw.fill([x, y, 3.0, bh], 0xFFFF_7040);
    draw.text(&text, [x + 3.0 + pad_x, y + 4.0], 0xFFF5_EFE6, true);
}

pub fn clear() {
    *CLIENT_COLONY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    SUPPRESS_PAUSE.store(false, Ordering::SeqCst);
}
