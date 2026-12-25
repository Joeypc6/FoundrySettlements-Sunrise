use super::preview;
use super::screens::CampKey;
use super::state::{with_state, State};
use super::{buildings, huts, lang, world, DIMENSION};
use crate::core::blueprint::{self, Blueprint};
use crate::core::build_menu::{Entry, EntryTarget};
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::hall::Txt;
use crate::core::placement::{self, CellState, PlacementError};
use crate::core::preview::Ghost;
use crate::core::tutorial::{Action, Deed};
use crate::core::{Counts, Pos};
use crate::{tr, trx};
use mod_api::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const MOD_ID: &str = "foundry_settlements";
const ROTATE_KEY_ID: &str = "build_rotate";
const NET_MODE: &str = "foundry_settlements:build_place_mode";
const NET_ASK: &str = "foundry_settlements:build_place_ask";
const NET_REPLY: &str = "foundry_settlements:build_place_reply";
const NET_ACTION: &str = "foundry_settlements:build_place_action";

const ASK_EVERY: u64 = 3;
const ASK_AGAIN: u64 = 40;
const ASK_REACH: f64 = 16.0;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct ModeSync {
    active: bool,
    entry_id: String,
    entry_name: String,
    cost: Vec<(String, u32)>,
    missing: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct PlaceAsk {
    entry_id: String,
    at: Pos,
    rot: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct PlaceReply {
    ask: PlaceAsk,
    ghost: Option<Ghost>,
    missing: Vec<(String, u32)>,
    refusal: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum PlaceAction {
    Place { entry_id: String, at: Pos, rot: u8, keep: bool },
    Cancel,
}

static MODE_TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static ASK_TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();
static REPLY_TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static ACTION_TO_SERVER: OnceLock<ToServer<String>> = OnceLock::new();

struct ClientMode {
    entry_id: String,
    entry_name: String,
    rot: u8,
    cost: Vec<(String, u32)>,
    missing: Vec<(String, u32)>,
    last_ask: Option<(PlaceAsk, u64)>,
    ghost_ok: bool,
    refusal: Option<String>,
}

static CLIENT_MODE: Mutex<Option<ClientMode>> = Mutex::new(None);
static CLIENT_TICKS: AtomicU64 = AtomicU64::new(0);

pub fn register(r: &mut dyn Registrar) {
    r.register_key_mapping(
        KeyRegistration::new(ROTATE_KEY_ID, "key.keyboard.r")
            .label("key.foundry_settlements.build_rotate")
            .category("key.categories.foundry_settlements")
            .context(KeyConflictContext::InGame),
    );
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let mode = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET_MODE.into()), |parts, _cx| {
        let sync: ModeSync = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        got_mode(sync);
        Ok(())
    });
    let ask = reg.play_to_server_typed::<String>(PayloadId(NET_ASK.into()), |json, cx| {
        let ask: PlaceAsk = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        handle_ask(host, player, ask);
        Ok(())
    });
    let reply = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET_REPLY.into()), |parts, cx| {
        let reply: PlaceReply = ::serde_json::from_str(&parts.concat()).map_err(|e| e.to_string())?;
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        got_reply(host, reply);
        Ok(())
    });
    let action = reg.play_to_server_typed::<String>(PayloadId(NET_ACTION.into()), |json, cx| {
        let action: PlaceAction = ::serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        handle_action(host, player, action);
        Ok(())
    });
    let _ = MODE_TO_CLIENT.set(mode);
    let _ = ASK_TO_SERVER.set(ask);
    let _ = REPLY_TO_CLIENT.set(reply);
    let _ = ACTION_TO_SERVER.set(action);
}

fn send_client(host: &mut dyn ServerHost, player: PlayerRef, token: Option<&ToClient<Vec<String>>>, json: &str) {
    let Some(token) = token else { return };
    if let Err(e) = token.send(host, player, &super::chunks(json, 4000)) {
        log::warn!("foundry: build placement packet wasn't sent: {e:?}");
    }
}

fn send_mode(host: &mut dyn ServerHost, player: PlayerRef, sync: &ModeSync) {
    if let Ok(json) = ::serde_json::to_string(sync) {
        send_client(host, player, MODE_TO_CLIENT.get(), &json);
    }
}

fn camp_by_key<'a>(s: &'a State, key: &CampKey) -> Option<&'a Camp> {
    s.camps.iter().find(|c| c.owner == key.0 && c.name == key.1)
}

fn camp_by_key_mut<'a>(s: &'a mut State, key: &CampKey) -> Option<&'a mut Camp> {
    s.camps.iter_mut().find(|c| c.owner == key.0 && c.name == key.1)
}

fn resolve_blueprint(host: &dyn Host, camp: &Camp, target: &EntryTarget) -> Option<(Blueprint, Vec<Blueprint>)> {
    match target {
        EntryTarget::Block { block, item } => Some((placement::block_blueprint(block, item), Vec::new())),
        EntryTarget::Hut { building_id, tier } => {
            let style = camp.style.clone().unwrap_or_else(|| buildings::FALLBACK.to_owned());
            let bp = if *tier <= 1 {
                huts::first_level(host, &style, building_id)?
            } else {
                let id = crate::core::building::file_id(building_id).unwrap_or_else(|| building_id.clone());
                buildings::styled(host, &style, &id, *tier)?
            };
            let bp = bp.with_mods(|id| camp.rt.mods.iter().any(|m| m == id));
            let levels = buildings::levels(host, &bp);
            Some((bp, levels))
        }
        EntryTarget::Zone(_) => None,
    }
}

fn needed_cells(bp: &Blueprint, origin: Pos, rot: u8, plot: (Pos, Pos)) -> Vec<Pos> {
    let rot = rot % 4;
    let mut set = HashSet::new();
    let mut min_y = i32::MAX;
    let mut occupied = Vec::new();
    for part in &bp.parts {
        let r = blueprint::rotate(part.at, rot);
        let at = [origin[0] + r[0], origin[1] + r[1], origin[2] + r[2]];
        min_y = min_y.min(at[1]);
        occupied.push(at);
        set.insert(at);
        let turn = part.facing.map(|f| (f + rot) % 4);
        for (other, _, _) in blueprint::companions(&part.block, at, turn) {
            min_y = min_y.min(other[1]);
            occupied.push(other);
            set.insert(other);
        }
    }
    for p in occupied {
        if p[1] == min_y {
            set.insert([p[0], p[1] - 1, p[2]]);
        }
    }
    if min_y != i32::MAX && bp.building_id().is_some_and(|b| crate::core::mine_ask::is_mining_site(&b)) {
        if let Some(ground) = crate::core::mine_ask::underground_box(plot, min_y) {
            set.extend(crate::core::mine_ask::ground_sample_cells(ground));
        }
    }
    set.extend(crate::core::mine_shaft::shaft_cells(bp, origin, rot));
    for (_, spot) in crate::core::work_spot::spots_of(bp, origin, rot) {
        set.insert(spot);
    }
    if let Some(volume) = &bp.volume {
        for rel in volume.air() {
            let r = blueprint::rotate(rel, rot);
            set.insert([origin[0] + r[0], origin[1] + r[1], origin[2] + r[2]]);
        }
    }
    set.into_iter().collect()
}

fn sample_cells(host: &mut dyn ServerHost, level: LevelRef, positions: &[Pos]) -> HashMap<Pos, CellState> {
    positions.iter().map(|&p| (p, world::cell_state(host, level, p))).collect()
}

fn in_reach(host: &dyn ServerHost, player: PlayerRef, at: Pos) -> Option<LevelRef> {
    let level = player.level(host).filter(|&l| host.level(DIMENSION) == Some(l))?;
    let p = player.body(host)?.entity().position(host)?;
    let d = [p[0] - at[0] as f64 - 0.5, p[1] - at[1] as f64, p[2] - at[2] as f64 - 0.5];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= ASK_REACH * ASK_REACH).then_some(level)
}

fn stock_sources(host: &mut dyn ServerHost, level: LevelRef, camp_id: &CampKey) -> Vec<Pos> {
    let mut cargo = HashMap::new();
    let mut known = HashMap::new();
    let world = world::SunriseWorld { traversal: Default::default(),
        host: std::cell::RefCell::new(host), level, entities: HashMap::new(), cargo: &mut cargo,
        known: std::cell::RefCell::new(&mut known), uuids: HashMap::new(), hands: None, time: 0, night: false, power: None,
    };
    with_state(|s| camp_by_key(s, camp_id).map(|camp| camp.supply_containers(&world)).unwrap_or_default())
}
pub fn begin(host: &mut dyn ServerHost, player: PlayerRef, camp_id: &CampKey, entry: &Entry) {
    if matches!(entry.target, EntryTarget::Zone(_)) {
        with_state(|s| s.build_selections.clear(player.uuid()));
        send_mode(host, player, &ModeSync::default());
        let _ = player.tell(host, lang::text(&PlacementError::ZoneNotSupported.line()));
        return;
    }
    let stock = if let Some(level) = host.level(DIMENSION) {
        let stockpiles = stock_sources(host, level, camp_id);
        world::stockpile_counts(host, level, &stockpiles)
    } else {
        Counts::new()
    };
    let missing = placement::missing_materials(&entry.cost, &stock);
    let entry_name = entry.name.to_english();
    send_mode(
        host,
        player,
        &ModeSync {
            active: true,
            entry_id: entry.id.clone(),
            entry_name,
            cost: entry.cost.clone(),
            missing,
        },
    );
}

pub fn forget(uuid: u128) {
    with_state(|s| s.build_selections.clear(uuid));
}

struct PreparedPlacement {
    camp_id: CampKey,
    entry: Entry,
    bp: Blueprint,
    levels: Vec<Blueprint>,
    plot: (Pos, Pos),
    positions: Vec<Pos>,
}

fn prepare_for_player(host: &dyn ServerHost, uuid: u128, entry_id: &str, at: Pos, rot: u8) -> Option<PreparedPlacement> {
    let h: &dyn Host = host;
    with_state(|s| {
        let sel = s.build_selections.get(uuid)?;
        if sel.entry_id != entry_id {
            return None;
        }
        let camp = camp_by_key(s, &sel.camp)?;
        let entry = super::screens::selectable_entry(camp, uuid, entry_id)?;
        let (bp, levels) = resolve_blueprint(h, camp, &entry.target)?;
        let plot = placement::footprint(&bp, at, rot, &levels);
        let positions = needed_cells(&bp, at, rot, plot);
        Some(PreparedPlacement {
            camp_id: sel.camp.clone(),
            entry,
            bp,
            levels,
            plot,
            positions,
        })
    })
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    struct TestHost;
    impl Host for TestHost {}
    mod_api::impl_host_areas!(TestHost, except(items));
    impl mod_api::prelude::ItemsHost for TestHost {
        fn item_key(&self, _: &Identifier) -> Option<ItemKey> { None }
    }
    impl ServerHost for TestHost {}
    mod_api::impl_server_host_areas!(TestHost);

    #[test]
    fn stale_vanilla_selection_cannot_prepare_a_new_order() {
        let uuid = 0x563_1210;
        let camp = Camp::new(uuid, "stale-vanilla-selection", [0, 64, 0]);
        let key = (uuid, camp.name.clone());
        let id = "block:minecraft:oak_planks";
        with_state(|s| {
            s.camps.push(camp);
            s.build_selections.select(uuid, crate::core::build_menu::BuildSelection {
                camp: key.clone(), entry_id: id.into(),
                target: EntryTarget::Block { block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into() },
            });
        });
        assert!(prepare_for_player(&TestHost, uuid, id, [1, 64, 1], 0).is_none());
        with_state(|s| {
            s.build_selections.clear(uuid);
            s.camps.retain(|camp| (camp.owner, &camp.name) != (key.0, &key.1));
        });
    }
}

fn handle_ask(host: &mut dyn ServerHost, player: PlayerRef, ask: PlaceAsk) {
    let rot = ask.rot % 4;
    let Some(level) = in_reach(&*host, player, ask.at) else {
        let reply = PlaceReply { ask, ghost: None, missing: Vec::new(), refusal: None };
        if let Ok(json) = ::serde_json::to_string(&reply) {
            send_client(host, player, REPLY_TO_CLIENT.get(), &json);
        }
        return;
    };
    let Some(prep) = prepare_for_player(&*host, player.uuid(), &ask.entry_id, ask.at, rot) else {
        send_mode(host, player, &ModeSync::default());
        return;
    };
    if rot != 0 {
        super::tutorial::note(player.uuid(), Deed::Did(Action::RotatePreview));
    }
    let cells = sample_cells(host, level, &prep.positions);
    let stockpiles = stock_sources(host, level, &prep.camp_id);
    let stock = world::stockpile_counts(host, level, &stockpiles);
    let missing = placement::missing_materials(&prep.entry.cost, &stock);
    let verdict = with_state(|s| {
        let Some(camp) = camp_by_key(s, &prep.camp_id) else {
            return Err(PlacementError::OutsideLand { colony: prep.camp_id.1.clone() });
        };
        let claim = Claim::of(camp);
        let other_claims: Vec<Claim> = s.camps.iter().filter(|c| c.owner != prep.camp_id.0 || c.name != prep.camp_id.1).map(Claim::of).collect();
        placement::validate_with_claims(camp, &claim, &other_claims, &prep.bp, ask.at, rot, prep.plot, |p| {
            cells.get(&p).cloned().unwrap_or(CellState::Unloaded)
        })
    });
    let mut g = placement::ghost_of(&prep.bp, ask.at, rot, prep.plot);
    g.ok = verdict.is_ok();
    let refusal = verdict.as_ref().err().map(|e| e.line().to_english());
    g.label = match &verdict {
        Ok(()) => Txt::from(prep.entry.name.clone()),
        Err(why) => Txt::from(crate::line!("preview.foundry_settlements.refused", "%s: %s", prep.entry.name.clone(), why.line())),
    };
    let reply = PlaceReply { ask, ghost: Some(g), missing, refusal };
    if let Ok(json) = ::serde_json::to_string(&reply) {
        send_client(host, player, REPLY_TO_CLIENT.get(), &json);
    }
}

fn handle_action(host: &mut dyn ServerHost, player: PlayerRef, action: PlaceAction) {
    let uuid = player.uuid();
    match action {
        PlaceAction::Cancel => {
            with_state(|s| s.build_selections.clear(uuid));
            send_mode(host, player, &ModeSync::default());
        }
        PlaceAction::Place { entry_id, at, rot, keep } => {
            let rot = rot % 4;
            let Some(level) = in_reach(&*host, player, at) else {
                let _ = player.tell(host, tr!("message.foundry_settlements.build_too_far", "Too far away to place."));
                return;
            };
            let Some(prep) = prepare_for_player(&*host, uuid, &entry_id, at, rot) else {
                with_state(|s| s.build_selections.clear(uuid));
                send_mode(host, player, &ModeSync::default());
                return;
            };
            let cells = sample_cells(host, level, &prep.positions);
            let placed = with_state(|s| {
                let other_claims: Vec<Claim> = s.camps.iter().filter(|c| c.owner != prep.camp_id.0 || c.name != prep.camp_id.1).map(Claim::of).collect();
                let Some(camp) = camp_by_key_mut(s, &prep.camp_id) else {
                    return Err(PlacementError::OutsideLand { colony: prep.camp_id.1.clone() }.line());
                };
                let claim = Claim::of(camp);
                placement::validate_with_claims(camp, &claim, &other_claims, &prep.bp, at, rot, prep.plot, |p| {
                    cells.get(&p).cloned().unwrap_or(CellState::Unloaded)
                })
                .map_err(|e| e.line())?;
                let id = camp.place_order(prep.bp.clone(), at, rot, None, &prep.levels, None)?;
                s.dirty = true;
                if !keep {
                    s.build_selections.clear(uuid);
                }
                Ok(id)
            });
            match placed {
                Ok(id) => {
                    let _ = player.tell(
                        host,
                        trx!(
                            "message.foundry_settlements.build_order_placed",
                            "Order #%s placed: %s.",
                            Text::literal(id.to_string()),
                            lang::text(&prep.entry.name)
                        ),
                    );
                    if !keep {
                        send_mode(host, player, &ModeSync::default());
                    } else {
                        let stockpiles = stock_sources(host, level, &prep.camp_id);
                        let stock = world::stockpile_counts(host, level, &stockpiles);
                        let missing = placement::missing_materials(&prep.entry.cost, &stock);
                        send_mode(
                            host,
                            player,
                            &ModeSync {
                                active: true,
                                entry_id: prep.entry.id,
                                entry_name: prep.entry.name.to_english(),
                                cost: prep.entry.cost,
                                missing,
                            },
                        );
                    }
                }
                Err(why) => {
                    let _ = player.tell(host, trx!("message.foundry_settlements.build_place_refused", "Cannot place here: %s.", lang::text(&why)));
                }
            }
        }
    }
}

// ---- Client ------------------------------------------------------------------------------------------------------

pub fn is_active() -> bool {
    CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn got_mode(sync: ModeSync) {
    let mut mode = CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner());
    if !sync.active {
        *mode = None;
        preview::clear_build_ghost();
        return;
    }
    let keep_rot = mode.as_ref().filter(|m| m.entry_id == sync.entry_id).map_or(0, |m| m.rot);
    *mode = Some(ClientMode {
        entry_id: sync.entry_id,
        entry_name: sync.entry_name,
        rot: keep_rot,
        cost: sync.cost,
        missing: sync.missing,
        last_ask: None,
        ghost_ok: true,
        refusal: None,
    });
}

fn got_reply(host: &mut dyn ClientHost, reply: PlaceReply) {
    let mut mode = CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = mode.as_mut() else {
        preview::clear_build_ghost();
        return;
    };
    if m.last_ask.as_ref().map(|(a, _)| a) != Some(&reply.ask) {
        return;
    }
    m.missing = reply.missing;
    m.refusal = reply.refusal;
    m.ghost_ok = reply.ghost.as_ref().is_some_and(|g| g.ok);
    preview::set_build_ghost(&*host, reply.ghost);
}

fn send_action(host: &mut dyn ClientHost, action: &PlaceAction) {
    if let (Some(token), Ok(json)) = (ACTION_TO_SERVER.get(), ::serde_json::to_string(action)) {
        if let Err(e) = token.send(host, &json) {
            log::warn!("foundry: build placement action wasn't sent: {e:?}");
        }
    }
}

fn cancel_local(host: &mut dyn ClientHost) {
    *CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    preview::clear_build_ghost();
    send_action(host, &PlaceAction::Cancel);
}

fn rotate_local(delta: i32) {
    let mut mode = CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = mode.as_mut() {
        m.rot = placement::rotate_step(m.rot, delta);
        m.last_ask = None;
    }
}

fn target_cell(host: &dyn ClientHost) -> Option<Pos> {
    let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else {
        return None;
    };
    Some(crate::core::preview::placement_cell(
        [pos.x, pos.y, pos.z],
        hit.face,
        host.block_states().replaceable(state) == Some(true),
    ))
}

pub fn client_tick(host: &mut dyn ClientHost) {
    if host.local_player().is_none() {
        clear();
        return;
    }
    let now = CLIENT_TICKS.fetch_add(1, Ordering::Relaxed);
    if !is_active() {
        return;
    }
    if host.playing() {
        if let Ok(mapping) = host.mod_key_mapping(MOD_ID, ROTATE_KEY_ID) {
            let mut steps = 0i32;
            while mapping.consume_click(host).unwrap_or(false) {
                steps += 1;
            }
            if steps > 0 {
                rotate_local(steps);
            }
        }
    }
    let cell = if host.playing() { target_cell(&*host) } else { None };
    let mut mode = CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = mode.as_mut() else {
        return;
    };
    let Some(at) = cell else {
        if m.last_ask.take().is_some() {
            preview::clear_build_ghost();
        }
        return;
    };
    let ask = PlaceAsk { entry_id: m.entry_id.clone(), at, rot: m.rot };
    let due = match m.last_ask.as_ref() {
        Some((prev, when)) if *prev == ask => now >= when + ASK_AGAIN,
        Some((_, when)) => now >= when + ASK_EVERY,
        None => true,
    };
    if !due {
        return;
    }
    m.last_ask = Some((ask.clone(), now));
    drop(mode);
    if let (Some(token), Ok(json)) = (ASK_TO_SERVER.get(), ::serde_json::to_string(&ask)) {
        if let Err(e) = token.send(host, &json) {
            log::warn!("foundry: build placement ask wasn't sent: {e:?}");
        }
    }
}

pub fn mouse_scrolling(host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
    if !is_active() || !host.playing() {
        return Flow::Continue;
    }
    let delta = if event.accumulated[1] != 0 {
        if event.accumulated[1] > 0 { 1 } else { -1 }
    } else if event.scroll[1].abs() > f64::EPSILON {
        if event.scroll[1] > 0.0 { 1 } else { -1 }
    } else {
        return Flow::Continue;
    };
    rotate_local(delta);
    Flow::Cancel
}

pub fn interaction_key(host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
    if !is_active() || !host.playing() {
        return Flow::Continue;
    }
    match event.key {
        InteractionKey::Attack => {
            event.swing_hand = false;
            if event.attempt == InteractionAttempt::Press {
                let keep = host.modifiers().shift();
                if let Some(at) = target_cell(&*host) {
                    let req = {
                        let mode = CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner());
                        mode.as_ref().map(|m| PlaceAction::Place {
                            entry_id: m.entry_id.clone(),
                            at,
                            rot: m.rot,
                            keep,
                        })
                    };
                    if let Some(action) = req {
                        send_action(host, &action);
                    }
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

pub fn render_hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if !host.playing() {
        return;
    }
    let (entry_name, cost, missing, refusal, ok) = {
        let mode = CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(m) = mode.as_ref() else { return };
        (m.entry_name.clone(), m.cost.clone(), m.missing.clone(), m.refusal.clone(), m.ghost_ok)
    };
    let controls = host
        .translate("hud.foundry_settlements.build_hint")
        .unwrap_or_else(|| "R rotate, left-click place, right-click cancel".to_owned());
    let text = placement::hint_line(&controls, &entry_name, &cost, &missing, refusal.as_deref());
    let [w, h] = draw.size();
    let pad_x = 8.0;
    let lines = placement::wrap_hint(&text, w - 19.0 - pad_x * 2.0, |s| draw.text_width(s));
    let bw = lines.iter().map(|line| draw.text_width(line)).fold(0.0, f32::max) + pad_x * 2.0 + 3.0;
    let bh = 6.0 + 10.0 * lines.len() as f32;
    let x = ((w - bw) * 0.5).max(8.0);
    let y = (h - 40.0 - bh).max(8.0);
    let accent = if !ok {
        0xFFFF_4040
    } else if !missing.is_empty() {
        0xFFFF_B040
    } else {
        0xFF40_FF60
    };
    draw.fill([x, y, bw, bh], 0xB818_1410);
    draw.fill([x, y, 3.0, bh], accent);
    for (i, line) in lines.iter().enumerate() {
        draw.text(line, [x + 3.0 + pad_x, y + 4.0 + 10.0 * i as f32], 0xFFF5_EFE6, true);
    }
}

pub fn clear() {
    *CLIENT_MODE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    preview::clear_build_ghost();
}
