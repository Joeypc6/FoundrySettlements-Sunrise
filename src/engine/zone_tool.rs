use super::DIMENSION;
use super::lang;
use super::screens::CampKey;
use super::state::with_state;
use crate::core::{Line, Pos};
use crate::core::areas::{Target, tool_box};
use crate::core::camp::{Camp, ZoneKind};
use crate::core::claims::Claim;
use crate::core::permissions::Action;
use crate::core::work_spot::{self, WorkArea};
use crate::core::zone_tool::{
    ClientAction, ERASE_COLOR, INVALID_COLOR, PAINT_COLOR, REMOVE_CONFIRM_COLOR, SyncPacket, ZONE_REACH, ZoneError, ZoneOutline, ZoneToolMode, aim_cell, cancel_mode, claim_holds_box,
    can_select_zone, layer_height, pick_zone, preview_color, rename_selected_zone, snap_end, validate_box, validate_box_raw, validate_corner, zone_color,
};
use crate::tr;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const NET_ACTION: &str = "foundry_settlements:zone_tool_action";
const NET_SYNC: &str = "foundry_settlements:zone_tool_sync";
const NET_OVERLAY: &str = "foundry_settlements:zone_overlay";
const MOD_ID: &str = "foundry_settlements";
const OVERLAY_INTERVAL: u64 = 10;
const OVERLAY_TTL: u32 = 30;
const MAX_OVERLAY_ZONES: usize = 128;

static TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<String>> = OnceLock::new();
static OVERLAY_TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static ALWAYS_SHOW: OnceLock<SettingKey> = OnceLock::new();

#[derive(Clone, Debug)]
struct ServerSession {
    nonce: u64,
    camp: CampKey,
    mode: ZoneToolMode,
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
static RENAME_SCREEN: AtomicBool = AtomicBool::new(false);
static OPEN_RENAME: AtomicU64 = AtomicU64::new(0);
static EDITOR_RENAME: AtomicU64 = AtomicU64::new(0);
static CLOSE_RENAME: AtomicU64 = AtomicU64::new(0);
static SESSIONS: Mutex<Option<HashMap<u128, ServerSession>>> = Mutex::new(None);
static CLIENT: Mutex<Option<SyncPacket>> = Mutex::new(None);
static OVERLAY: Mutex<Option<(OverlayPacket, u32)>> = Mutex::new(None);
static CLIENT_LEVEL: Mutex<Option<LevelRef>> = Mutex::new(None);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct OverlayPacket {
    authorized: bool,
    build_open: bool,
    zones: Vec<ZoneOutline>,
    work: Vec<WorkArea>,
}

fn same_session(request: u64, current: u64) -> bool {
    request != 0 && request == current
}

fn rename_session_matches(request: u64, current: u64, mode: ZoneToolMode) -> bool {
    same_session(request, current) && matches!(mode, ZoneToolMode::Rename { pending: Some(_) } | ZoneToolMode::NameArea { .. })
}

fn opens_rename(previous: Option<&SyncPacket>, packet: &SyncPacket) -> bool {
    matches!(packet.active, Some(ZoneToolMode::NameArea { .. })) && previous.is_none_or(|old| old.session != packet.session)
        || matches!(packet.active, Some(ZoneToolMode::Rename { pending: Some(_) })) && previous.is_some_and(|old| old.session != 0 && old.session == packet.session && matches!(old.active, Some(ZoneToolMode::Rename { pending: None })))
}

fn visible(always: bool, build_open: bool, key_down: bool, tool_active: bool) -> bool {
    always || build_open || key_down || tool_active
}

pub fn register(r: &mut dyn Registrar) {
    let spec = SettingSpec::toggle("zone_overlay", "setting.foundry_settlements.zone_overlay", false)
        .tooltip("setting.foundry_settlements.zone_overlay.tip");
    match r.register_setting(spec) {
        Ok(key) => { let _ = ALWAYS_SHOW.set(key); }
        Err(e) => log::error!("Foundry Settlements: the zone overlay setting was refused: {e}"),
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let to_server = reg.play_to_server_typed::<String>(PayloadId(NET_ACTION.into()), |json, cx| {
        let action: ClientAction = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        handle_action(host, player, action);
        Ok(())
    });
    let to_client = reg.play_to_client_typed::<String>(PayloadId(NET_SYNC.into()), |json, _cx| {
        let packet: SyncPacket = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        apply_sync(packet);
        Ok(())
    });
    let overlay = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET_OVERLAY.into()), |parts, _cx| {
        let packet: OverlayPacket = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        if !packet.authorized { *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None; }
        *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) = Some((packet, OVERLAY_TTL));
        Ok(())
    });
    let _ = OVERLAY_TO_CLIENT.set(overlay);
    let _ = TO_SERVER.set(to_server);
    let _ = TO_CLIENT.set(to_client);
}

fn send_sync(host: &mut dyn ServerHost, player: PlayerRef, packet: &SyncPacket) {
    let mut packet = packet.clone();
    packet.session = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|sessions| sessions.get(&player.uuid())).map_or(0, |session| session.nonce);
    let (Some(token), Ok(json)) = (TO_CLIENT.get(), ::serde_json::to_string(&packet)) else { return };
    if let Err(e) = token.send(host, player, &json) {
        log::warn!("foundry: zone tool sync wasn't sent: {e:?}");
    }
}

fn send_inactive(host: &mut dyn ServerHost, player: PlayerRef) {
    send_sync(host, player, &SyncPacket { session: 0, camp: None, active: None, claim_heart: [0, 0, 0], claim_radius: 0, zones: Vec::new(), area: Vec::new() });
}

fn build_sync(camp_id: &CampKey, mode: Option<ZoneToolMode>) -> Option<SyncPacket> {
    with_state(|s| {
        let camp = s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)?;
        let claim = Claim::of(camp);
        let zones = camp.zones.iter().map(ZoneOutline::of).collect();
        let area = match mode {
            Some(ZoneToolMode::Paint { target, .. }) => camp.area_outline(target, MAX_OVERLAY_ZONES),
            _ => Vec::new(),
        };
        Some(SyncPacket { session: 0, camp: Some((format!("{:032x}", camp_id.0), camp_id.1.clone())), active: mode, claim_heart: claim.heart(), claim_radius: claim.radius, zones, area })
    })
}

pub fn start_draw(host: &mut dyn ServerHost, player: PlayerRef, camp_id: CampKey, kind: ZoneKind) {
    let mode = ZoneToolMode::Draw { kind, first: None };
    {
        let mut guard = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
        guard.get_or_insert_with(HashMap::new).insert(player.uuid(), ServerSession { nonce: NEXT_SESSION.fetch_add(1, Ordering::Relaxed), camp: camp_id.clone(), mode });
    }
    if let Some(packet) = build_sync(&camp_id, Some(mode)) {
        send_sync(host, player, &packet);
    }
    let _ = player.tell(
        host,
        tr!("message.foundry_settlements.zone_tool_start", "%s zone: click start corner, then end corner (right-click or Esc to cancel).", kind.name()),
    );
}

pub fn start_remove(host: &mut dyn ServerHost, player: PlayerRef, camp_id: CampKey) {
    let has_zones = with_state(|s| {
        s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1).is_some_and(|c| !c.zones.is_empty())
    });
    if !has_zones {
        cancel_for(host, player);
        let _ = player.tell(host, tr!("message.foundry_settlements.zone_tool_no_zones", "This colony has no zones to remove."));
        return;
    }
    let mode = ZoneToolMode::Remove { pending: None };
    {
        let mut guard = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
        guard.get_or_insert_with(HashMap::new).insert(player.uuid(), ServerSession { nonce: NEXT_SESSION.fetch_add(1, Ordering::Relaxed), camp: camp_id.clone(), mode });
    }
    if let Some(packet) = build_sync(&camp_id, Some(mode)) {
        send_sync(host, player, &packet);
    }
    let _ = player.tell(
        host,
        tr!("message.foundry_settlements.zone_tool_remove_start", "Remove zone: click a zone outline to select it, click again to remove (right-click or Esc to cancel)."),
    );
}

pub fn start_rename(host: &mut dyn ServerHost, player: PlayerRef, camp_id: CampKey) {
    let has_zones = with_state(|s| s.camps.iter().find(|c| c.owner == camp_id.0 && c.name == camp_id.1).is_some_and(|c| !c.zones.is_empty()));
    if !has_zones {
        cancel_for(host, player);
        let _ = player.tell(host, tr!("message.foundry_settlements.stockpile_rename_empty", "This colony has no zones to rename."));
        return;
    }
    let mode = ZoneToolMode::Rename { pending: None };
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(player.uuid(), ServerSession { nonce: NEXT_SESSION.fetch_add(1, Ordering::Relaxed), camp: camp_id.clone(), mode });
    if let Some(packet) = build_sync(&camp_id, Some(mode)) { send_sync(host, player, &packet); }
    let _ = player.tell(host, tr!("message.foundry_settlements.stockpile_rename_start", "Rename zone: click a zone outline (right-click or Esc to cancel)."));
}

fn begin(host: &mut dyn ServerHost, player: PlayerRef, camp: CampKey, mode: ZoneToolMode) {
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(player.uuid(), ServerSession { nonce: NEXT_SESSION.fetch_add(1, Ordering::Relaxed), camp: camp.clone(), mode });
    if let Some(packet) = build_sync(&camp, Some(mode)) {
        send_sync(host, player, &packet);
    }
}

pub fn start_paint(host: &mut dyn ServerHost, player: PlayerRef, camp: CampKey, target: Target, erase: bool) {
    begin(host, player, camp, ZoneToolMode::Paint { target, erase, first: None });
    let _ = player.tell(
        host,
        if erase {
            tr!("message.foundry_settlements.area_erase_start", "Erase: click two corners, again and again (right-click or Esc to stop).")
        } else {
            tr!("message.foundry_settlements.area_paint_start", "Paint: click two corners, again and again (right-click or Esc to stop).")
        },
    );
}

pub fn start_name_area(host: &mut dyn ServerHost, player: PlayerRef, camp: CampKey, id: u32) {
    begin(host, player, camp, ZoneToolMode::NameArea { id });
}

/// Changes the settlement's areas for a player; `None` when it may not (any more).
fn change_areas(s: &mut super::state::State, uuid: u128, key: &CampKey, change: impl FnOnce(&mut Camp) -> Result<(), Line>) -> Option<Result<(), Line>> {
    let camp = s.camps.iter_mut().find(|c| c.owner == key.0 && c.name == key.1)?;
    if !camp.admits(uuid) || !camp.can(uuid, Action::ManageAreas) {
        return None;
    }
    let done = change(camp);
    s.dirty |= done.is_ok();
    Some(done)
}

fn paint(camp: &mut Camp, target: Target, erase: bool, first: Option<Pos>, pos: Pos) -> Result<(), Line> {
    let Some(start) = first else {
        let claim = Claim::of(camp);
        return if claim_holds_box(claim.heart(), claim.radius, pos, pos) { Ok(()) } else { Err(ZoneError::OutsideClaim.line()) };
    };
    let cut = tool_box(start, pos);
    camp.area_paint(target, cut.min(), cut.max(), erase)
}

/// One click of the paint tool: the first corner, or the box to the second.
fn paint_click(host: &mut dyn ServerHost, player: PlayerRef, mut session: ServerSession, pos: Pos) {
    let ZoneToolMode::Paint { target, erase, first } = session.mode else { return };
    if !within_reach(&*host, player, pos) {
        return;
    }
    let uuid = player.uuid();
    let done = with_state(|s| change_areas(s, uuid, &session.camp, |camp| paint(camp, target, erase, first, pos)));
    match done {
        None => {
            forget(uuid);
            send_inactive(host, player);
        }
        Some(Err(why)) => {
            let _ = player.tell(host, lang::text(&why));
        }
        Some(Ok(())) => {
            session.mode = ZoneToolMode::Paint { target, erase, first: if first.is_none() { Some(pos) } else { None } };
            let (camp, mode) = (session.camp.clone(), session.mode);
            if let Some(map) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                map.insert(uuid, session);
            }
            if let Some(packet) = build_sync(&camp, Some(mode)) {
                send_sync(host, player, &packet);
            }
        }
    }
}

pub fn cancel_for(host: &mut dyn ServerHost, player: PlayerRef) {
    let removed = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|m| m.remove(&player.uuid())).is_some();
    if removed {
        send_inactive(host, player);
    }
}

pub fn forget(player: u128) {
    if let Some(m) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&player);
    }
}

pub fn reset() {
    *SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn clear_client() {
    RENAME_SCREEN.store(false, Ordering::Relaxed);
    OPEN_RENAME.store(0, Ordering::Relaxed);
    EDITOR_RENAME.store(0, Ordering::Relaxed);
    CLOSE_RENAME.store(0, Ordering::Relaxed);
    *CLIENT_LEVEL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn sync_overlays(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % OVERLAY_INTERVAL != 0 || host.level(DIMENSION) != Some(level) { return; }
    let Some(token) = OVERLAY_TO_CLIENT.get() else { return };
    for player in host.players().server_players() {
        let at = if player.level(&*host) == Some(level) { player.body(&*host).and_then(|body| body.entity().position(&*host)) } else { None };
        let denied = || (OverlayPacket { authorized: false, build_open: false, zones: Vec::new(), work: Vec::new() }, Vec::new(), Vec::new());
        let (mut packet, mut candidates, hands) = with_state(|s| {
            let Some(at) = at else { return denied() };
            let pos = at.map(|n| n.floor() as i32);
            let Some(i) = crate::core::claims::own_colony_at(&s.camps, player.uuid(), pos) else {
                return denied();
            };
            let camp = &s.camps[i];
            let build_open = s.screens.get(&player.uuid()).is_some_and(|open| {
                open.camp.0 == camp.owner && open.camp.1 == camp.name && matches!(open.screen, crate::core::screens::Screen::Build(_))
            });
            let mut zones: Vec<_> = camp.zones.iter().map(ZoneOutline::of).collect();
            zones.sort_by(|a, b| {
                let dist = |z: &ZoneOutline| {
                    let x = (f64::from(z.min[0]) + f64::from(z.max[0]) + 1.0) / 2.0 - at[0];
                    let zc = (f64::from(z.min[2]) + f64::from(z.max[2]) + 1.0) / 2.0 - at[2];
                    x * x + zc * zc
                };
                dist(a).total_cmp(&dist(b)).then(a.id.cmp(&b.id))
            });
            zones.truncate(MAX_OVERLAY_ZONES);
            (OverlayPacket { authorized: true, build_open, zones, work: Vec::new() }, camp.spot_candidates(), camp.hand_stations())
        });
        let view: &dyn Host = &*host;
        let facing = |p: Pos| -> Option<String> {
            let meta = view.block_states().metadata()?;
            level.block_state(view, p)?.property(&*meta, "facing").ok().flatten().map(str::to_owned)
        };
        candidates.extend(hands.into_iter().map(|p| work_spot::hand_spot(p, facing(p).as_deref())));
        if let Some(at) = at {
            let dist = |p: &Pos| (f64::from(p[0]) + 0.5 - at[0]).powi(2) + (f64::from(p[2]) + 0.5 - at[2]).powi(2);
            candidates.sort_by(|a, b| dist(&a.1).total_cmp(&dist(&b.1)).then(a.0.cmp(&b.0)));
        }
        packet.work = work_spot::placed_areas(&candidates, |p| level.block_state(view, p)?.block().id(view).map(str::to_owned));
        packet.work.truncate(MAX_OVERLAY_ZONES);
        if let Ok(json) = ::serde_json::to_string(&packet) {
            if let Err(e) = token.send(host, player, &super::chunks(&json, 4000)) {
                log::warn!("foundry: zone overlay sync wasn't sent: {e:?}");
            }
        }
    }
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let level = host.local_player().and_then(|player| player.level(host));
    let changed = {
        let mut previous = CLIENT_LEVEL.lock().unwrap_or_else(|e| e.into_inner());
        let changed = previous.is_some() && *previous != level;
        *previous = level;
        changed
    };
    if changed || level.is_none() {
        OPEN_RENAME.store(0, Ordering::Relaxed);
        EDITOR_RENAME.store(0, Ordering::Relaxed);
        CLOSE_RENAME.store(0, Ordering::Relaxed);
        *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    if host.mod_screen().is_none() {
        let nonce = OPEN_RENAME.swap(0, Ordering::Relaxed);
        let current = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|state| state.active.is_some_and(|mode| rename_session_matches(nonce, state.session, mode)));
        if current {
            RENAME_SCREEN.store(true, Ordering::Relaxed);
            if !host.mod_screen_open(MOD_ID) { RENAME_SCREEN.store(false, Ordering::Relaxed); }
        }
    }
    let nonce = CLOSE_RENAME.swap(0, Ordering::Relaxed);
    if nonce != 0 { send_action(host, &ClientAction::CancelRename { session: nonce }); }
    let mut overlay = OVERLAY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, ttl)) = overlay.as_mut() {
        *ttl = ttl.saturating_sub(1);
        if *ttl == 0 {
            *overlay = None;
            *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }
}

fn within_reach(host: &dyn ServerHost, player: PlayerRef, pos: Pos) -> bool {
    player.body(host).and_then(|body| body.entity().position(host)).is_some_and(|p| {
        let d = [p[0] - (pos[0] as f64 + 0.5), p[1] - (pos[1] as f64 + 0.5), p[2] - (pos[2] as f64 + 0.5)];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= ZONE_REACH * ZONE_REACH
    })
}

fn handle_action(host: &mut dyn ServerHost, player: PlayerRef, action: ClientAction) {
    let uuid = player.uuid();
    let session = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&uuid).cloned());
    let Some(mut session) = session else {
        send_inactive(host, player);
        return;
    };

    if let ClientAction::CancelRename { session: nonce } = action {
        if rename_session_matches(nonce, session.nonce, session.mode) {
            forget(uuid);
            send_inactive(host, player);
        }
        return;
    }

    if matches!(action, ClientAction::Cancel) {
        let next = cancel_mode(session.mode);
        let msg = match (session.mode, next) {
            (ZoneToolMode::Draw { first: Some(_), .. } | ZoneToolMode::Paint { first: Some(_), .. }, Some(_)) => {
                tr!("message.foundry_settlements.zone_tool_corner_cancelled", "Start corner cancelled.")
            }
            (ZoneToolMode::Remove { pending: Some(_) }, Some(_)) => {
                tr!("message.foundry_settlements.zone_tool_remove_cancelled", "Zone removal cancelled.")
            }
            _ => tr!("message.foundry_settlements.zone_tool_closed", "Zone tool closed."),
        };
        if let Some(m) = next {
            session.mode = m;
            if let Some(map) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                map.insert(uuid, session.clone());
            }
            if let Some(packet) = build_sync(&session.camp, Some(m)) {
                send_sync(host, player, &packet);
            }
        } else {
            forget(uuid);
            send_inactive(host, player);
        }
        let _ = player.tell(host, msg);
        return;
    }

    let in_overworld = player.level(&*host).is_some_and(|l| host.level(DIMENSION) == Some(l));
    if !in_overworld {
        forget(uuid);
        send_inactive(host, player);
        return;
    }

    match (session.mode, action) {
        (ZoneToolMode::Paint { .. }, ClientAction::ClickCorner { pos }) => paint_click(host, player, session, pos),
        (ZoneToolMode::NameArea { id }, ClientAction::NameArea { session: nonce, id: asked, name }) if id == asked && same_session(nonce, session.nonce) => {
            let done = with_state(|s| change_areas(s, uuid, &session.camp, |camp| camp.area_rename(id, &name)));
            forget(uuid);
            send_inactive(host, player);
            match done {
                None => {}
                Some(Ok(())) => {
                    let _ = player.tell(host, tr!("message.foundry_settlements.area_changed", "Area %s was changed.", name.trim()));
                }
                Some(Err(why)) => {
                    let _ = player.tell(host, lang::text(&why));
                }
            }
        }
        (ZoneToolMode::Draw { kind, first: None }, ClientAction::ClickCorner { pos }) => {
            if !within_reach(&*host, player, pos) {
                return;
            }
            let check = with_state(|s| {
                let camp = s.camps.iter().find(|c| c.owner == session.camp.0 && c.name == session.camp.1)?;
                if !camp.admits(uuid) || !camp.can(uuid, Action::ManageHuts) {
                    return None;
                }
                let claim = Claim::of(camp);
                Some(validate_corner(camp, &claim, kind, pos))
            });
            match check {
                None => {
                    forget(uuid);
                    send_inactive(host, player);
                }
                Some(Err(err)) => {
                    let _ = player.tell(host, lang::text(&err.line()));
                }
                Some(Ok(())) => {
                    let next = ZoneToolMode::Draw { kind, first: Some(pos) };
                    session.mode = next;
                    if let Some(map) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        map.insert(uuid, session.clone());
                    }
                    if let Some(packet) = build_sync(&session.camp, Some(next)) {
                        send_sync(host, player, &packet);
                    }
                    let _ = player.tell(
                        host,
                        tr!(
                            "message.foundry_settlements.zone_tool_first_set",
                            "Start corner set at (%s, %s, %s). Click end corner, or right-click / Esc to cancel.",
                            pos[0],
                            pos[1],
                            pos[2]
                        ),
                    );
                }
            }
        }
        (ZoneToolMode::Draw { kind, first: Some(start) }, ClientAction::ClickCorner { pos }) => {
            if !within_reach(&*host, player, pos) {
                return;
            }
            let snapped = snap_end(kind, start, pos);
            let res = with_state(|s| {
                let camp = s.camps.iter_mut().find(|c| c.owner == session.camp.0 && c.name == session.camp.1)?;
                if !camp.admits(uuid) || !camp.can(uuid, Action::ManageHuts) {
                    return None;
                }
                let claim = Claim::of(camp);
                let (min, max) = match validate_box(camp, &claim, kind, start, snapped) {
                    Ok(bounds) => bounds,
                    Err(err) => return Some(Err(err.line())),
                };
                match camp.add_zone(kind, min, max) {
                    Ok(id) => {
                        s.dirty = true;
                        Some(Ok(id))
                    }
                    Err(line) => Some(Err(line)),
                }
            });
            match res {
                None => {
                    forget(uuid);
                    send_inactive(host, player);
                }
                Some(Err(line)) => {
                    let _ = player.tell(host, lang::text(&line));
                }
                Some(Ok(id)) => {
                    forget(uuid);
                    send_inactive(host, player);
                    let _ = player.tell(
                        host,
                        tr!("message.foundry_settlements.zone_marked", "Zone #%s (%s) marked.", id, format!("{kind:?}")),
                    );
                }
            }
        }
        (mode @ (ZoneToolMode::Remove { .. } | ZoneToolMode::Rename { .. }), ClientAction::Rename { session: nonce, camp: expected, zone_id, name }) => {
            let pending = match mode { ZoneToolMode::Remove { pending } | ZoneToolMode::Rename { pending } => pending, _ => None };
            let changed = with_state(|s| {
                let Some(camp) = s.camps.iter_mut().find(|c| c.owner == session.camp.0 && c.name == session.camp.1) else { return false };
                let changed = same_session(nonce, session.nonce) && rename_selected_zone(camp, uuid, &expected, pending, zone_id, &name);
                if changed { s.dirty = true; }
                changed
            });
            if changed {
                if let Some(packet) = build_sync(&session.camp, Some(session.mode)) { send_sync(host, player, &packet); }
                let _ = player.tell(host, tr!("message.foundry_settlements.zone_renamed", "Zone renamed."));
            } else {
                let _ = player.tell(host, tr!("message.foundry_settlements.zone_rename_refused", "Could not rename the selected zone. Use a name of 1 to 48 characters."));
            }
        }
        (ZoneToolMode::Rename { pending: None }, ClientAction::SelectZone { session: nonce, zone_id: Some(id) }) => {
            let allowed = same_session(nonce, session.nonce) && with_state(|s| s.camps.iter().find(|c| c.owner == session.camp.0 && c.name == session.camp.1).is_some_and(|c| can_select_zone(c, uuid, id)));
            if allowed {
                session.mode = ZoneToolMode::Rename { pending: Some(id) };
                if let Some(map) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { map.insert(uuid, session.clone()); }
                if let Some(packet) = build_sync(&session.camp, Some(session.mode)) { send_sync(host, player, &packet); }
            }
        }
        (ZoneToolMode::Remove { pending }, ClientAction::ClickRemove { zone_id }) => {
            let Some(id) = zone_id else {
                let _ = player.tell(host, tr!("message.foundry_settlements.zone_tool_aim_zone", "Aim at a zone outline to remove it."));
                return;
            };
            if pending == Some(id) {
                let outcome = with_state(|s| {
                    let camp = s.camps.iter_mut().find(|c| c.owner == session.camp.0 && c.name == session.camp.1)?;
                    if !camp.admits(uuid) || !camp.can(uuid, Action::ManageHuts) {
                        return None;
                    }
                    let removed = camp.remove_zone(id);
                    if removed {
                        s.dirty = true;
                    }
                    Some((removed, !camp.zones.is_empty()))
                });
                match outcome {
                    None => {
                        forget(uuid);
                        send_inactive(host, player);
                    }
                    Some((true, has_more)) => {
                        let _ = player.tell(host, tr!("message.foundry_settlements.zone_removed", "Zone #%s removed.", id));
                        if has_more {
                            let next = ZoneToolMode::Remove { pending: None };
                            session.mode = next;
                            if let Some(map) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                                map.insert(uuid, session.clone());
                            }
                            if let Some(packet) = build_sync(&session.camp, Some(next)) {
                                send_sync(host, player, &packet);
                            }
                        } else {
                            forget(uuid);
                            send_inactive(host, player);
                        }
                    }
                    Some((false, _)) => {
                        let _ = player.tell(host, tr!("message.foundry_settlements.no_zone", "No zone #%s.", id));
                    }
                }
            } else {
                let found = with_state(|s| {
                    let camp = s.camps.iter().find(|c| c.owner == session.camp.0 && c.name == session.camp.1)?;
                    if !camp.admits(uuid) || !camp.can(uuid, Action::ManageHuts) {
                        return None;
                    }
                    Some(camp.zones.iter().find(|z| z.id == id).map(|z| z.kind))
                });
                match found {
                    None => {
                        forget(uuid);
                        send_inactive(host, player);
                    }
                    Some(None) => {
                        let _ = player.tell(host, tr!("message.foundry_settlements.no_zone", "No zone #%s.", id));
                    }
                    Some(Some(kind)) => {
                        let next = ZoneToolMode::Remove { pending: Some(id) };
                        session.mode = next;
                        if let Some(map) = SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                            map.insert(uuid, session.clone());
                        }
                        if let Some(packet) = build_sync(&session.camp, Some(next)) {
                            send_sync(host, player, &packet);
                        }
                        let _ = player.tell(
                            host,
                            tr!(
                                "message.foundry_settlements.zone_tool_remove_confirm",
                                "Click %s zone #%s again to remove it, press R to rename, or right-click / Esc to cancel.",
                                kind.name(),
                                id
                            ),
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

// ---- Client ------------------------------------------------------------------------------------------------------

fn apply_sync(packet: SyncPacket) {
    let mut guard = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    if opens_rename(guard.as_ref(), &packet) { OPEN_RENAME.store(packet.session, Ordering::Relaxed); }
    else if guard.as_ref().is_some_and(|old| old.session != packet.session || old.active != packet.active) { OPEN_RENAME.store(0, Ordering::Relaxed); }
    if packet.active.is_none() {
        OPEN_RENAME.store(0, Ordering::Relaxed);
        *guard = None;
    } else {
        *guard = Some(packet);
    }
}

fn send_action(host: &mut dyn ClientHost, action: &ClientAction) {
    let (Some(token), Ok(json)) = (TO_SERVER.get(), ::serde_json::to_string(action)) else { return };
    if let Err(e) = token.send(host, &json) {
        log::warn!("foundry: zone tool action wasn't sent: {e:?}");
    }
}

fn is_container_block(id: &str) -> bool {
    id.contains("chest") || id.contains("barrel") || id.contains("ice_box") || id.contains("shulker") || id.contains("drawer") || id.contains("crate")
}

fn aimed_draw_cell(host: &dyn ClientHost, kind: ZoneKind) -> Option<Pos> {
    let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else { return None };
    let container = state.block().id(host).is_some_and(is_container_block);
    Some(aim_cell(kind, [pos.x, pos.y, pos.z], hit.face, container))
}

fn aimed_block(host: &dyn ClientHost) -> Option<Pos> {
    match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    }
}

fn aimed_zone(host: &dyn ClientHost, zones: &[ZoneOutline]) -> Option<u32> {
    let player = host.local_player()?;
    let fallback = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    };
    let entity = player.body(host)?.entity();
    // `view_vector` is server only: the client's look comes from its yaw and pitch.
    let (Some(eye), Some(look)) = (entity.eye_position(host), entity.rotation(host)) else {
        return fallback.and_then(|p| zones.iter().find(|z| z.contains(p)).map(|z| z.id));
    };
    looked_at_zone(zones, eye, look, fallback)
}

fn looked_at_zone(zones: &[ZoneOutline], eye: [f64; 3], [yaw, pitch]: [f32; 2], fallback: Option<Pos>) -> Option<u32> {
    pick_zone(zones, eye, crate::core::hitboxes::look_dir(yaw, pitch), 32.0, fallback)
}

pub fn interaction_key_mapping_triggered(host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
    let snapshot = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(state) = snapshot else { return Flow::Continue };
    let Some(mode) = state.active else { return Flow::Continue };
    match event.key {
        InteractionKey::Attack => {
            event.swing_hand = false;
            if event.attempt == InteractionAttempt::Press && event.hand == Hand::Main {
                match mode {
                    ZoneToolMode::Draw { kind, .. } => {
                        if let Some(pos) = aimed_draw_cell(&*host, kind) {
                            send_action(host, &ClientAction::ClickCorner { pos });
                        }
                    }
                    ZoneToolMode::Remove { .. } => {
                        let zone_id = aimed_zone(&*host, &state.zones);
                        send_action(host, &ClientAction::ClickRemove { zone_id });
                    }
                    ZoneToolMode::Rename { pending: None } => {
                        let zone_id = aimed_zone(&*host, &state.zones);
                        send_action(host, &ClientAction::SelectZone { session: state.session, zone_id });
                    }
                    ZoneToolMode::Paint { .. } => {
                        if let Some(pos) = aimed_block(&*host) {
                            send_action(host, &ClientAction::ClickCorner { pos });
                        }
                    }
                    ZoneToolMode::Rename { pending: Some(_) } | ZoneToolMode::NameArea { .. } => {}
                }
            }
            Flow::Cancel
        }
        InteractionKey::Use => {
            event.swing_hand = false;
            if event.attempt == InteractionAttempt::Press && event.hand == Hand::Main {
                send_action(host, &ClientAction::Cancel);
            }
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

pub fn input_key(host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
    if event.action == KeyAction::Press && event.key == "key.keyboard.r" {
        let selected = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|state| matches!(state.active, Some(ZoneToolMode::Remove { pending: Some(_) })));
        if selected && host.mod_screen().is_none() {
            RENAME_SCREEN.store(true, Ordering::Relaxed);
            if !host.mod_screen_open(MOD_ID) { RENAME_SCREEN.store(false, Ordering::Relaxed); }
        }
        return;
    }
    if event.action != KeyAction::Press || event.key != "key.keyboard.escape" {
        return;
    }
    let active = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.active.is_some());
    if active {
        send_action(host, &ClientAction::Cancel);
    }
}

fn is_rename_screen(screen: &ScreenView<'_>) -> bool {
    RENAME_SCREEN.load(Ordering::Relaxed) && screen.id == "mod" && screen.mod_screen == Some(MOD_ID)
}

fn paper_origin(rect: [f32; 4]) -> [f32; 2] {
    [rect[0] + (rect[2] - 400.0) / 2.0, rect[1] + (rect[3] - 244.0) / 2.0]
}

pub fn screen_init(event: &mut ScreenInitPostEvent<'_>) {
    if !is_rename_screen(event.screen) { return; }
    let naming = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|state| match state.active {
        Some(ZoneToolMode::NameArea { id }) => Some((id, state.session)),
        _ => None,
    });
    if let Some((id, session)) = naming {
        EDITOR_RENAME.store(session, Ordering::Relaxed);
        name_field(event, move |name| ClientAction::NameArea { session, id, name });
        return;
    }
    let selected = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|state| {
        let Some(ZoneToolMode::Remove { pending: Some(id) } | ZoneToolMode::Rename { pending: Some(id) }) = state.active else { return None };
        state.zones.iter().find(|zone| zone.id == id).and_then(|_| state.camp.clone().map(|camp| (id, camp, state.session, matches!(state.active, Some(ZoneToolMode::Rename { .. })))))
    });
    let Some((id, camp, session, rename_stockpile)) = selected else { return };
    EDITOR_RENAME.store(if rename_stockpile { session } else { 0 }, Ordering::Relaxed);
    name_field(event, move |name| ClientAction::Rename { session, camp: camp.clone(), zone_id: id, name });
}

fn name_field(event: &mut ScreenInitPostEvent<'_>, action: impl Fn(String) -> ClientAction + Send + Sync + 'static) {
    let [x, y] = paper_origin(event.screen.rect);
    let field = TextField::new([x + 90.0, y + 104.0, 220.0, 20.0], 48)
        .hint(tr!("ui.foundry_settlements.zone_rename_hint", "Zone name - press Enter"))
        .on_submit(move |name, host| {
            send_action(host, &action(name.to_owned()));
            host.mod_screen_close(MOD_ID);
        });
    // Focused, so the name can be typed at once.
    let field = event.widgets.add_text_field(field);
    event.widgets.set_initial_focus(field);
}

pub fn screen_background(host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
    if !is_rename_screen(event.screen) { return; }
    let [x, y] = paper_origin(event.screen.rect);
    let dir = crate::core::ui::layout::SPRITE_DIR;
    let draw = &mut *event.draw;
    draw.sprite(&format!("{dir}builder_paper_wide2"), [0.0, 0.0, 400.0, 244.0], [x, y, 400.0, 244.0], None);
    draw.sprite(&format!("{dir}builder_sketch_left"), [0.0, 0.0, 6.0, 15.0], [x + 24.0, y + 12.0, 6.0, 15.0], None);
    draw.sprite(&format!("{dir}builder_sketch_center"), [0.0, 0.0, 154.0, 15.0], [x + 30.0, y + 12.0, 346.0, 15.0], None);
    draw.sprite(&format!("{dir}builder_sketch_right"), [0.0, 0.0, 6.0, 15.0], [x + 376.0, y + 12.0, 6.0, 15.0], None);
    let title = host.translate("ui.foundry_settlements.zone_rename_title").unwrap_or_else(|| "Rename zone".to_owned());
    let hint = host.translate("ui.foundry_settlements.zone_rename_hint").unwrap_or_else(|| "Zone name - press Enter".to_owned());
    let title_x = x + (400.0 - draw.text_width(&title)) / 2.0;
    let hint_x = x + (400.0 - draw.text_width(&hint)) / 2.0;
    draw.text(&title, [title_x, y + 16.0], crate::core::ui::layout::TITLE, false);
    draw.text(&hint, [hint_x, y + 80.0], crate::core::ui::layout::INK, false);
}

pub fn screen_closing(event: &ScreenClosingEvent<'_>) {
    if is_rename_screen(event.screen) {
        RENAME_SCREEN.store(false, Ordering::Relaxed);
        let nonce = EDITOR_RENAME.swap(0, Ordering::Relaxed);
        if nonce != 0 { CLOSE_RENAME.store(nonce, Ordering::Relaxed); }
    }
}

fn box_lines(a: Pos, b: Pos, color: u32, width: f32, depth: WorldDepth) -> Vec<WorldLine> {
    let lo = [a[0] as f64, a[1] as f64, a[2] as f64];
    let hi = [b[0] as f64 + 1.0, b[1] as f64 + 1.0, b[2] as f64 + 1.0];
    let c = |x: bool, y: bool, z: bool| [if x { hi[0] } else { lo[0] }, if y { hi[1] } else { lo[1] }, if z { hi[2] } else { lo[2] }];
    let mut out = Vec::with_capacity(12);
    for &(p, q) in &[
        ((false, false, false), (true, false, false)),
        ((false, false, true), (true, false, true)),
        ((false, true, false), (true, true, false)),
        ((false, true, true), (true, true, true)),
        ((false, false, false), (false, false, true)),
        ((true, false, false), (true, false, true)),
        ((false, true, false), (false, true, true)),
        ((true, true, false), (true, true, true)),
        ((false, false, false), (false, true, false)),
        ((true, false, false), (true, true, false)),
        ((false, false, true), (false, true, true)),
        ((true, false, true), (true, true, true)),
    ] {
        out.push(WorldLine::new(c(p.0, p.1, p.2), c(q.0, q.1, q.2), color, width, depth));
    }
    out
}

fn label_pos(min: Pos, max: Pos) -> [f64; 3] {
    [(min[0] + max[0]) as f64 / 2.0 + 0.5, max[1] as f64 + 1.35, (min[2] + max[2]) as f64 / 2.0 + 0.5]
}

fn draw_work_areas(draw: &mut dyn WorldDrawContext, areas: &[WorkArea]) {
    for area in areas {
        let p = area.spot;
        let [x, y, z] = [f64::from(p[0]), f64::from(p[1]) + 0.02, f64::from(p[2])];
        let fill = (work_spot::COLOR & 0x00FF_FFFF) | 0x6000_0000;
        let _ = draw.quads(&[WorldQuad::new([[x, y, z], [x, y, z + 1.0], [x + 1.0, y, z + 1.0], [x + 1.0, y, z]], fill, WorldDepth::Tested)]);
        let _ = draw.lines(&box_lines(p, p, (work_spot::COLOR & 0x00FF_FFFF) | 0x9000_0000, 1.5, WorldDepth::Tested));
        let key = format!("block.{}", area.station.replace(':', "."));
        let _ = draw.name_tag(label_pos(p, p), &Text::translate(key, vec![]), NameTagOptions::new(true, true, 0xF0));
    }
}

/// The painted area with its see-through ground, and the box the next click makes.
fn draw_painting(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext, state: &SyncPacket, erase: bool, first: Option<Pos>) {
    for b in &state.area {
        let (min, max) = (b.min(), b.max());
        let _ = draw.lines(&box_lines(min, max, (PAINT_COLOR & 0x00FF_FFFF) | 0x9000_0000, 1.5, WorldDepth::Tested));
        let [x0, y, z0] = [f64::from(min[0]), f64::from(min[1]) + 2.02, f64::from(min[2])];
        let (x1, z1) = (f64::from(max[0]) + 1.0, f64::from(max[2]) + 1.0);
        let _ = draw.quads(&[WorldQuad::new([[x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]], (PAINT_COLOR & 0x00FF_FFFF) | 0x6000_0000, WorldDepth::Tested)]);
    }
    let aimed = aimed_block(host);
    let Some(from) = first.or(aimed) else { return };
    let cut = tool_box(from, aimed.unwrap_or(from));
    let ok = claim_holds_box(state.claim_heart, state.claim_radius, cut.min(), cut.max());
    let color = if !ok { INVALID_COLOR } else if erase { ERASE_COLOR } else { PAINT_COLOR };
    let _ = draw.lines(&box_lines(cut.min(), cut.max(), color, 2.5, WorldDepth::ThroughWalls));
    if !ok {
        let _ = draw.name_tag(label_pos(cut.min(), cut.max()), &lang::text(&ZoneError::OutsideClaim.line()), NameTagOptions::new(true, true, 0xF0));
    }
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    let snapshot = CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mode = snapshot.as_ref().and_then(|state| state.active);
    let overlay = OVERLAY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let always = ALWAYS_SHOW.get().is_some_and(|key| host.setting_bool(*key).unwrap_or(false));
    let key_down = host.mod_key_mapping("foundry_settlements", "build_menu").is_ok_and(|key| key.is_down(host).unwrap_or(false));
    let build_open = overlay.as_ref().is_some_and(|(packet, _)| packet.build_open);
    if !visible(always, build_open, key_down, mode.is_some()) { return; }
    if let Some((packet, _)) = overlay.as_ref() { draw_work_areas(draw, &packet.work); }
    if let (Some(ZoneToolMode::Paint { erase, first, .. }), Some(state)) = (mode, snapshot.as_ref()) {
        draw_painting(host, draw, state, erase, first);
        return;
    }
    let zones = if let Some(state) = snapshot.as_ref().filter(|s| s.active.is_some()) {
        &state.zones
    } else if let Some((packet, _)) = overlay.as_ref() {
        &packet.zones
    } else { return };

    let hovered = matches!(mode, Some(ZoneToolMode::Remove { .. } | ZoneToolMode::Rename { .. })).then(|| aimed_zone(host, zones)).flatten();
    for z in zones {
        let (color, width, depth) = match mode {
            Some(ZoneToolMode::Remove { pending }) if pending == Some(z.id) => (REMOVE_CONFIRM_COLOR, 3.0, WorldDepth::ThroughWalls),
            Some(ZoneToolMode::Remove { .. }) if hovered == Some(z.id) => (0xFFFF_FFFF, 2.5, WorldDepth::ThroughWalls),
            Some(ZoneToolMode::Remove { .. }) => (zone_color(z.kind), 2.0, WorldDepth::ThroughWalls),
            Some(ZoneToolMode::Rename { .. }) if hovered == Some(z.id) => (0xFFFF_FFFF, 2.5, WorldDepth::ThroughWalls),
            Some(ZoneToolMode::Rename { .. }) => (zone_color(z.kind), 2.0, WorldDepth::ThroughWalls),
            _ => ((zone_color(z.kind) & 0x00FF_FFFF) | 0x9000_0000, 1.5, WorldDepth::Tested),
        };
        let _ = draw.lines(&box_lines(z.min, z.max, color, width, depth));
        let x0 = f64::from(z.min[0]);
        let x1 = f64::from(z.max[0]) + 1.0;
        let y = layer_height(z.kind, z.min, z.max);
        let z0 = f64::from(z.min[2]);
        let z1 = f64::from(z.max[2]) + 1.0;
        let quad = WorldQuad::new([[x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]], (zone_color(z.kind) & 0x00FF_FFFF) | 0x6000_0000, WorldDepth::Tested);
        let _ = draw.quads(&[quad]);
        {
            let label = if matches!(mode, Some(ZoneToolMode::Remove { pending }) if pending == Some(z.id)) {
                tr!("ui.foundry_settlements.zone_remove_confirm_tag", "Remove #%s %s? Click again", z.id, z.kind.name())
            } else {
                Text::literal(z.label())
            };
            let _ = draw.name_tag(label_pos(z.min, z.max), &label, NameTagOptions::new(true, true, 0xF0));
        }
    }

    if let (Some(ZoneToolMode::Draw { kind, first }), Some(state)) = (mode, snapshot.as_ref()) {
        let aimed = aimed_draw_cell(host, kind);
        let Some((start, end)) = (match (first, aimed) {
            (Some(a), Some(b)) => Some((a, snap_end(kind, a, b))),
            (Some(a), None) => Some((a, a)),
            (None, Some(b)) => Some((b, b)),
            (None, None) => None,
        }) else {
            return;
        };
        let verdict = validate_box_raw(state.claim_heart, state.claim_radius, &state.zones, kind, start, end);
        let (min, max) = crate::core::zone_tool::normalize_box(start, end);
        let color = preview_color(kind, verdict.is_ok());
        let _ = draw.lines(&box_lines(min, max, color, 2.5, WorldDepth::ThroughWalls));
        let tag = match verdict {
            Ok(_) => {
                let dims = [max[0] - min[0] + 1, max[1] - min[1] + 1, max[2] - min[2] + 1];
                if first.is_some() {
                    Text::literal(format!("{} ({}x{}x{})", kind.name(), dims[0], dims[1], dims[2]))
                } else {
                    Text::literal(format!("{} (start)", kind.name()))
                }
            }
            Err(err) => lang::text(&err.line()),
        };
        let _ = draw.name_tag(label_pos(min, max), &tag, NameTagOptions::new(true, true, 0xF0));
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::{looked_at_zone, opens_rename, paper_origin, rename_session_matches, same_session, visible};
    use crate::core::camp::ZoneKind;
    use crate::core::zone_tool::{SyncPacket, ZoneOutline, ZoneToolMode};

    #[test]
    fn looking_down_into_a_zone_picks_it_with_no_block_under_the_crosshair_inside() {
        let zones = [ZoneOutline { id: 4, kind: ZoneKind::Stockpile, min: [-6, 100, -6], max: [-4, 100, -4], name: None }];
        let eye = [-4.5, 101.62, -7.5];
        assert_eq!(looked_at_zone(&zones, eye, [0.0, 20.0], None), Some(4));
        assert_eq!(looked_at_zone(&zones, eye, [180.0, 20.0], None), None);
    }

    #[test]
    fn closing_editor_cannot_cancel_a_replacement_session_or_other_mode() {
        let rename = ZoneToolMode::Rename { pending: Some(7) };
        assert!(rename_session_matches(42, 42, rename));
        assert!(!rename_session_matches(42, 43, rename));
        assert!(!rename_session_matches(0, 0, rename));
        assert!(!rename_session_matches(42, 42, ZoneToolMode::Rename { pending: None }));
        assert!(!rename_session_matches(42, 42, ZoneToolMode::Remove { pending: Some(7) }));
    }

    #[test]
    fn rename_editor_opens_only_for_selection_in_current_session() {
        let mut previous = SyncPacket { session: 42, camp: None, active: Some(ZoneToolMode::Rename { pending: None }), claim_heart: [0; 3], claim_radius: 0, zones: Vec::new(), area: Vec::new() };
        let mut selected = previous.clone();
        selected.active = Some(ZoneToolMode::Rename { pending: Some(7) });
        assert!(opens_rename(Some(&previous), &selected));
        previous.session = 43;
        assert!(!opens_rename(Some(&previous), &selected));
        assert!(!opens_rename(None, &selected));
        assert!(!opens_rename(Some(&selected), &selected));
        assert!(!rename_session_matches(42, 43, selected.active.unwrap()));
    }

    #[test]
    fn rename_paper_is_centered_in_the_screen() {
        assert_eq!(paper_origin([0.0, 0.0, 800.0, 600.0]), [200.0, 178.0]);
    }

    #[test]
    fn stale_rename_session_is_refused() {
        assert!(same_session(42, 42));
        assert!(!same_session(41, 42));
        assert!(!same_session(0, 0));
    }

    #[test]
    fn painting_and_naming_an_area_need_the_right_at_every_click() {
        use super::{Target, change_areas, paint};
        use crate::core::permissions::Rank;
        let (mut camp, _, _) = crate::core::ui::paper_tests::camp();
        for (who, rank) in [(5, Rank::Officer), (6, Rank::Member), (8, Rank::Friend)] {
            camp.permissions.set_rank(who, rank);
        }
        let (at, id) = (camp.center, camp.area_add(Some("Yard")).unwrap());
        let key = (camp.owner, camp.name.clone());
        let before = camp.areas.clone();
        let mut s = crate::engine::state::State::default();
        s.camps.push(camp);
        for who in [6, 8, 9] {
            for first in [None, Some(at)] {
                assert!(change_areas(&mut s, who, &key, |c| paint(c, Target::Area(id), false, first, at)).is_none(), "{who}");
            }
            assert!(change_areas(&mut s, who, &key, |c| paint(c, Target::Home, true, Some(at), at)).is_none());
            assert!(change_areas(&mut s, who, &key, |c| c.area_rename(id, "Mine")).is_none());
        }
        assert!(s.camps[0].areas == before && !s.dirty);
        assert_eq!(change_areas(&mut s, 5, &key, |c| paint(c, Target::Area(id), false, None, at)), Some(Ok(())));
        assert!(s.camps[0].areas == before, "one corner paints nothing");
        assert_eq!(change_areas(&mut s, 5, &key, |c| paint(c, Target::Area(id), false, Some(at), at)), Some(Ok(())));
        assert_eq!(change_areas(&mut s, 5, &key, |c| c.area_rename(id, "Field")), Some(Ok(())));
        let area = s.camps[0].areas.get(id).unwrap();
        assert!(area.contains(at) && area.name == "Field" && s.dirty);
    }

    #[test]
    fn overlay_visibility_follows_each_trigger() {
        assert!(!visible(false, false, false, false));
        assert!(visible(true, false, false, false));
        assert!(visible(false, true, false, false));
        assert!(visible(false, false, true, false));
        assert!(visible(false, false, false, true));
    }
}
