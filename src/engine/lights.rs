//! LIGHT1: Sunrise adapter for carried and dynamic lights (issue #153).
//!
//! Feeds Sunrise in two complementary ways:
//! 1. **Sunrise Extras dynamic lights**: syncs a colonist's carried torch/lantern into its mob
//!    `OffHand` (only on change, never overwriting a real offhand item) and keeps `remaining_fire_ticks`
//!    alive on burning colonists, so Sunrise's client-side `dynamic_light_sources` automatically
//!    lights them (and raider torch carriers, whose `OffHand` is already managed by `raid_fire`).
//! 2. **`Hooks::visuals` (`ColoredLight`)**: syncs active dynamic light sources (carried torches/lanterns,
//!    raider torch carriers, burning colonists/animals/buildings) to clients on change only via a
//!    `Wire` packet, ranked by priority and distance within Sunrise's `native_frame_visuals` cap.
//!
//! Client `visuals` touches only the client-local `CLIENT_LIGHTS` mutex and never locks server `state`.

use super::state::{self, State, with_state};
use super::DIMENSION;
use crate::core::lights::{
    self, BURNING_LEVEL, COLORED_LAMP_BLOCK, DynamicLight, LIGHTING_TOOL_ITEM, LampColor,
    LightSourceKind, RAID_ALARM_BLOCK, Settings, TORCH_LEVEL, VISUAL_LIGHT_CAP, VISUAL_MAX_DIST,
};
use crate::core::Pos;
use crate::core::body::Rng;
use crate::core::camp::Camp;
use crate::core::event_scope::{self, EventScope, Ground, Sky};
use crate::tr;
use mod_api::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const NET_LIGHTS: &str = "foundry_settlements:lights";
const FIRE_KEEPALIVE_TICKS: i32 = 40;
const QUEUE_CAP: usize = 512;
const ECLIPSE_FOG: u8 = 20;
const HAZE_FOG: u8 = 65;
/// Ash flakes tried each client tick, and how far around the player.
const ASH_FLAKES: usize = 90;
const ASH_REACH: f64 = 14.0;

/// Block-change notifications queued without locking `STATE`, drained on the overworld tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LightNote {
    Lamp { pos: Pos, color: LampColor, lit: bool },
    Alarm { pos: Pos, lit: bool },
    Removed(Pos),
}

static QUEUE: Mutex<Vec<LightNote>> = Mutex::new(Vec::new());
static PENDING_ALARM_LIT: Mutex<Vec<(Pos, bool)>> = Mutex::new(Vec::new());
static CLIENT_START: OnceLock<Instant> = OnceLock::new();
static ASH: OnceLock<ParticleKey> = OnceLock::new();
static ASH_TICK: AtomicU64 = AtomicU64::new(0);
static LAST_ASH_GAME_TIME: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

fn push_note(note: LightNote) {
    if let Ok(mut q) = QUEUE.lock() {
        if q.len() < QUEUE_CAP {
            q.push(note);
        }
    }
}

pub(crate) fn take_notes() -> Vec<LightNote> {
    QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

#[derive(Wire, Clone, Debug, PartialEq)]
struct WireLight {
    x: f64,
    y: f64,
    z: f64,
    kind: u8,
    level: u8,
    rgb: u32,
    radius: f32,
    intensity: f32,
    priority: u8,
}

/// A settlement's land and the percent of its fog's light an event leaves.
#[derive(Wire, Clone, Debug, PartialEq)]
struct WireSky {
    x: i32,
    z: i32,
    heart_x: i32,
    heart_z: i32,
    radius: i32,
    light: u8,
    ash: bool,
}

impl WireSky {
    fn ground(&self) -> Ground {
        Ground { center: [self.x, self.z], heart: [self.heart_x, self.heart_z], radius: self.radius }
    }
}

/// The percent of the fog's light `sky` leaves.
fn fog_left(sky: &Sky) -> u8 {
    if sky.eclipse { ECLIPSE_FOG } else if sky.hazy() || sky.ash.is_some() { HAZE_FOG } else { 100 }
}

/// Every settlement's land while any sky is dark, so a client knows where the darkness ends.
fn wire_skies(camps: &[Camp], time: u64) -> Vec<WireSky> {
    let scope = EventScope::of(camps, time, |_| None);
    if scope.skies.iter().all(|s| fog_left(s) >= 100) {
        return Vec::new();
    }
    let sky = |(g, s): (&Ground, &Sky)| WireSky { x: g.center[0], z: g.center[1], heart_x: g.heart[0], heart_z: g.heart[1], radius: g.radius, light: fog_left(s), ash: s.ash.is_some() };
    scope.grounds.iter().zip(&scope.skies).map(sky).collect()
}

#[derive(Wire, Clone, Debug, Default, PartialEq)]
struct LightFrame {
    enabled: bool,
    flicker: bool,
    sources: Vec<WireLight>,
    skies: Vec<WireSky>,
}

static TOKEN: OnceLock<ToClient<LightFrame>> = OnceLock::new();
static CLIENT_LIGHTS: Mutex<Option<LightFrame>> = Mutex::new(None);
static LAST_OFFHAND: Mutex<Option<HashMap<u128, Option<&'static str>>>> = Mutex::new(None);
static LAST_SENT: Mutex<Option<(bool, bool, Vec<([i32; 3], u8, u8, u32)>, Vec<WireSky>, u64)>> = Mutex::new(None);
static ELECTRIC_LANTERN_LIGHTS: Mutex<BTreeMap<u128, DynamicLight>> = Mutex::new(BTreeMap::new());

fn kind_to_u8(k: LightSourceKind) -> u8 {
    match k {
        LightSourceKind::BurningEntity => 0,
        LightSourceKind::BurningBuilding => 1,
        LightSourceKind::RaiderTorch => 2,
        LightSourceKind::CarriedLantern => 3,
        LightSourceKind::CarriedTorch => 4,
        LightSourceKind::CarriedSoul => 5,
        LightSourceKind::CarriedItem => 6,
        LightSourceKind::RaidAlarm => 7,
        LightSourceKind::ColoredLamp => 8,
        LightSourceKind::MedicalBay => 9,
        LightSourceKind::SoulFire => 10,
        LightSourceKind::Campfire => 11,
        LightSourceKind::Festival => 12,
        LightSourceKind::ElectricLantern => 13,
    }
}

fn kind_from_u8(v: u8) -> LightSourceKind {
    match v {
        0 => LightSourceKind::BurningEntity,
        1 => LightSourceKind::BurningBuilding,
        2 => LightSourceKind::RaiderTorch,
        3 => LightSourceKind::CarriedLantern,
        4 => LightSourceKind::CarriedTorch,
        5 => LightSourceKind::CarriedSoul,
        6 => LightSourceKind::CarriedItem,
        7 => LightSourceKind::RaidAlarm,
        8 => LightSourceKind::ColoredLamp,
        9 => LightSourceKind::MedicalBay,
        10 => LightSourceKind::SoulFire,
        11 => LightSourceKind::Campfire,
        12 => LightSourceKind::Festival,
        13 => LightSourceKind::ElectricLantern,
        _ => LightSourceKind::CarriedItem,
    }
}

fn tick_electric_lanterns(host: &mut dyn ServerHost, level: LevelRef, time: u64) -> Vec<DynamicLight> {
    let players = host.players().server_players();
    let online: std::collections::HashSet<u128> = players.iter().map(|p| p.uuid()).collect();
    let mut lights = ELECTRIC_LANTERN_LIGHTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    lights.retain(|uuid, _| online.contains(uuid));
    for player in players {
        if player.level(&*host) != Some(level) {
            lights.remove(&player.uuid());
            continue;
        }
        let Some(living) = player.body(&*host).map(|body| body.entity()) else {
            lights.remove(&player.uuid());
            continue;
        };
        let held = host.living(living)
            .and_then(|entity| entity.with_hand_item(&*host, Hand::Main, |view| view.project()))
            .flatten()
            .and_then(|stack| stack.item().id(&*host).map(str::to_owned));
        if held.as_deref() != Some(crate::core::lights::ELECTRIC_LANTERN_ITEM) {
            lights.remove(&player.uuid());
            continue;
        }
        let Some(pos) = living.position(&*host) else {
            lights.remove(&player.uuid());
            continue;
        };
        if time % 20 == 0 {
            if super::battery::spend_player_charge(host, player, crate::core::power::VoltageTier::Lv, 8) {
                lights.insert(player.uuid(), DynamicLight::new([pos[0], pos[1] + 1.0, pos[2]], LightSourceKind::ElectricLantern, 15));
            } else {
                lights.remove(&player.uuid());
            }
        } else if let Some(light) = lights.get_mut(&player.uuid()) {
            light.pos = [pos[0], pos[1] + 1.0, pos[2]];
        }
    }
    let snapshot = lights.values().copied().collect();
    *ELECTRIC_LANTERN_LIGHTS.lock().unwrap_or_else(|e| e.into_inner()) = lights;
    snapshot
}

impl From<&DynamicLight> for WireLight {
    fn from(l: &DynamicLight) -> Self {
        Self {
            x: l.pos[0],
            y: l.pos[1],
            z: l.pos[2],
            kind: kind_to_u8(l.kind),
            level: l.level,
            rgb: l.rgb,
            radius: l.radius,
            intensity: l.intensity,
            priority: l.priority,
        }
    }
}

impl From<&WireLight> for DynamicLight {
    fn from(w: &WireLight) -> Self {
        Self {
            pos: [w.x, w.y, w.z],
            kind: kind_from_u8(w.kind),
            level: w.level,
            rgb: w.rgb,
            radius: w.radius,
            intensity: w.intensity,
            priority: w.priority,
        }
    }
}

/// Registers the play-to-client dynamic lights payload handler.
pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<LightFrame>(
        PayloadId(NET_LIGHTS.into()),
        |frame, _cx| {
            if let Ok(mut guard) = CLIENT_LIGHTS.lock() {
                *guard = Some(frame);
            }
            Ok(())
        },
    );
    let _ = TOKEN.set(token);
    let _ = ASH.set(r.particle_key("minecraft:white_ash"));
}

/// `Hooks::block_changed` (server): tracks placement/removal of coloured lamps and raid alarm lights.
/// Never touches `STATE`.
pub fn block_changed(level: &dyn LevelHost, event: &BlockChangedEvent) {
    if event.dimension != LevelDimension::Overworld {
        return;
    }
    let states = level.block_states();
    let Some(meta) = states.metadata() else { return };
    let (Ok(old), Ok(new)) = (meta.name(event.old.block()), meta.name(event.new.block())) else { return };
    let old_ours = old == COLORED_LAMP_BLOCK || old == RAID_ALARM_BLOCK;
    let new_ours = new == COLORED_LAMP_BLOCK || new == RAID_ALARM_BLOCK;
    if !old_ours && !new_ours {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if new == COLORED_LAMP_BLOCK {
        let color = event.new.property(&*meta, "color").ok().flatten().and_then(LampColor::from_str).unwrap_or_default();
        let lit = event.new.property(&*meta, "lit").ok().flatten() != Some("false");
        push_note(LightNote::Lamp { pos, color, lit });
    } else if new == RAID_ALARM_BLOCK {
        let lit = event.new.property(&*meta, "lit").ok().flatten() == Some("true");
        push_note(LightNote::Alarm { pos, lit });
    } else {
        push_note(LightNote::Removed(pos));
    }
}

/// Drains queued block notes and updates raid alarm states under `STATE`.
pub fn level_tick(state: &mut State, time: u64) {
    for note in take_notes() {
        match note {
            LightNote::Lamp { pos, color, lit } => {
                if state.lights.lamp(pos) != Some(lights::LampEntry { color, lit }) {
                    state.lights.set_lamp(pos, color, lit);
                    state.dirty = true;
                }
            }
            LightNote::Alarm { pos, lit } => {
                if state.lights.alarm(pos).is_none() {
                    state.lights.set_alarm(pos, lit);
                    state.dirty = true;
                }
            }
            LightNote::Removed(pos) => {
                if state.lights.remove(pos) {
                    state.dirty = true;
                }
            }
        }
    }
    if time % 10 != 0 {
        return;
    }
    let changes = lights::update_alarm_states(
        &state.camps,
        &state.power,
        &mut state.lights,
        state.rules.lights_alarm,
        state.rules.power_enabled,
    );
    if !changes.is_empty() {
        state.dirty = true;
        if let Ok(mut pending) = PENDING_ALARM_LIT.lock() {
            pending.extend(changes);
        }
    }
}

/// Result of a state-safe lamp/alarm right-click (callable from `reentry_tests`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LampInteract {
    ColorSet(LampColor),
    Toggled(bool),
    AlarmStatus(bool),
}

pub(crate) fn try_lamp_interact(
    pos: Pos,
    block_id: &str,
    fallback_color: LampColor,
    fallback_lit: bool,
    dye: Option<LampColor>,
    tool: bool,
    crouching: bool,
) -> Option<LampInteract> {
    state::try_with_state(|state| match block_id {
        COLORED_LAMP_BLOCK => {
            if state.lights.lamp(pos).is_none() {
                state.lights.set_lamp(pos, fallback_color, fallback_lit);
                state.dirty = true;
            }
            if let Some(color) = dye {
                state.lights.set_lamp_color(pos, color)?;
                state.dirty = true;
                Some(LampInteract::ColorSet(color))
            } else if tool && crouching {
                let entry = state.lights.toggle_lamp(pos)?;
                state.dirty = true;
                Some(LampInteract::Toggled(entry.lit))
            } else if tool {
                let entry = state.lights.cycle_lamp_color(pos)?;
                state.dirty = true;
                Some(LampInteract::ColorSet(entry.color))
            } else {
                None
            }
        }
        RAID_ALARM_BLOCK if tool => {
            if state.lights.alarm(pos).is_none() {
                state.lights.set_alarm(pos, fallback_lit);
                state.dirty = true;
            }
            let active = state.lights.alarm(pos).is_some_and(|a| a.active);
            Some(LampInteract::AlarmStatus(active))
        }
        _ => None,
    })
    .flatten()
}

/// `Hooks::right_click_block` (server): dyes or lighting tool configure coloured lamps and inspect alarms.
pub fn right_click_block(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = event.click.stack else {
        return Flow::Continue;
    };
    let Some(item_id) = stack.item().id(&*host).map(str::to_owned) else {
        return Flow::Continue;
    };
    let tool = item_id == LIGHTING_TOOL_ITEM;
    let dye = LampColor::from_dye_item(&item_id);
    if !tool && dye.is_none() {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let pos = event.click.pos;
    let Some(block_state) = level.block_state(&*host, pos) else {
        return Flow::Continue;
    };
    let Some(block_id) = block_state.block().id(&*host).map(str::to_owned) else {
        return Flow::Continue;
    };
    if block_id != COLORED_LAMP_BLOCK && block_id != RAID_ALARM_BLOCK {
        return Flow::Continue;
    }
    let (fallback_color, fallback_lit) = host
        .block_states()
        .metadata()
        .map(|m| {
            let c = block_state.property(&*m, "color").ok().flatten().and_then(LampColor::from_str).unwrap_or_default();
            let l = block_state.property(&*m, "lit").ok().flatten() != Some("false");
            (c, l)
        })
        .unwrap_or((LampColor::White, true));
    let crouching = player.body(&*host).and_then(|body| body.entity().is_crouching(&*host)).unwrap_or(false);
    let Some(action) = try_lamp_interact(pos, &block_id, fallback_color, fallback_lit, dye, tool, crouching) else {
        return Flow::Continue;
    };
    let msg = match action {
        LampInteract::ColorSet(color) => {
            let _ = level.set_block_property(host, pos, "color", color.as_str(), BlockUpdateFlags::CLIENTS);
            tr!("message.foundry_settlements.lamp_color_set", "Lamp colour set to %s.", color.as_str())
        }
        LampInteract::Toggled(true) => {
            let _ = level.set_block_property(host, pos, "lit", "true", BlockUpdateFlags::CLIENTS);
            tr!("message.foundry_settlements.lamp_turned_on", "Coloured lamp turned on.")
        }
        LampInteract::Toggled(false) => {
            let _ = level.set_block_property(host, pos, "lit", "false", BlockUpdateFlags::CLIENTS);
            tr!("message.foundry_settlements.lamp_turned_off", "Coloured lamp turned off.")
        }
        LampInteract::AlarmStatus(true) => {
            tr!("message.foundry_settlements.alarm_status_active", "Raid alarm light: ACTIVE (raid in progress).")
        }
        LampInteract::AlarmStatus(false) => {
            tr!("message.foundry_settlements.alarm_status_standby", "Raid alarm light: Standby.")
        }
    };
    let _ = player.tell(host, msg);
    *event.cancellation_result = InteractionResult::Consume;
    Flow::Cancel
}

/// Snapshot gathered under `with_state`, then applied to host/network after state is released.
struct SyncSnapshot {
    enabled: bool,
    flicker: bool,
    visuals: Vec<DynamicLight>,
    offhands: Vec<(u128, Option<&'static str>)>,
    burning: Vec<u128>,
    skies: Vec<WireSky>,
}

fn gather_snapshot(host: &dyn ServerHost, level: LevelRef, time: u64) -> SyncSnapshot {
    with_state(|s| {
        let settings = Settings::of(&s.rules);
        let enabled = settings.dynamic || settings.colored || settings.alarm;
        let mut visuals = lights::store_visual_lights(&s.lights, settings);
        let mut offhands = Vec::new();
        let mut burning = Vec::new();
        let lit_block = |p: Pos| -> Option<String> {
            let state = level.block_state(host, p)?;
            let lit = host.block_states().metadata().is_some_and(|m| state.property(&*m, "lit").ok().flatten() == Some("true"));
            lit.then(|| state.block().id(host).map(str::to_owned)).flatten()
        };
        for camp in &s.camps {
            visuals.extend(lights::camp_colored_lights(camp, settings));
            visuals.extend(lights::hearth_lights(camp, settings, &lit_block));
            visuals.extend(lights::festival_lights(camp, settings, time));
            for c in &camp.colonists {
                let Some(e) = level.entity_by_uuid(host, EntityUuid(c.uuid)) else {
                    continue;
                };
                offhands.push((c.uuid, if settings.dynamic { c.carried_light_item } else { None }));
                if c.burning.is_some() {
                    burning.push(c.uuid);
                }
                if c.carried_light > 0 {
                    if let Some(p) = e.position(host) {
                        let kind = c.carried_light_kind.unwrap_or(LightSourceKind::CarriedTorch);
                        visuals.push(DynamicLight::new([p[0], p[1] + 1.1, p[2]], kind, c.carried_light));
                    }
                }
            }
            if settings.dynamic {
                for carrier in &camp.raid_ai.fire.torches {
                    if carrier.shown {
                        if let Some(e) = level.entity_by_uuid(host, EntityUuid(carrier.uuid)) {
                            if let Some(p) = e.position(host) {
                                visuals.push(DynamicLight::new(
                                    [p[0], p[1] + 1.1, p[2]],
                                    LightSourceKind::RaiderTorch,
                                    TORCH_LEVEL,
                                ));
                            }
                        }
                    }
                }
                for animal in &camp.herd {
                    if let Some(e) = level.entity_by_uuid(host, EntityUuid(animal.uuid)) {
                        if e.is_on_fire(host) == Some(true) {
                            if let Some(p) = e.position(host) {
                                visuals.push(DynamicLight::new(
                                    [p[0], p[1] + 0.8, p[2]],
                                    LightSourceKind::BurningEntity,
                                    BURNING_LEVEL,
                                ));
                            }
                        }
                    }
                }
            }
            for fire in &camp.fires.fires {
                visuals.push(DynamicLight::new(
                    [
                        f64::from(fire.at[0]) + 0.5,
                        f64::from(fire.at[1]) + 0.5,
                        f64::from(fire.at[2]) + 0.5,
                    ],
                    LightSourceKind::BurningBuilding,
                    BURNING_LEVEL,
                ));
            }
        }
        SyncSnapshot {
            enabled,
            flicker: settings.flicker,
            visuals,
            offhands,
            burning,
            skies: wire_skies(&s.camps, time),
        }
    })
}

/// Server: syncs carried light offhands (on change), burning fire ticks, and client visual lights
/// (on change, plus every 5 s for late joiners). Runs outside `with_state`.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    let electric_lanterns = tick_electric_lanterns(host, level, time);
    // 0. Apply queued raid alarm block-state updates outside `with_state`.
    let alarm_updates: Vec<(Pos, bool)> = PENDING_ALARM_LIT
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default();
    for (pos, lit) in alarm_updates {
        if level.block_state(&*host, pos).and_then(|s| s.block().id(&*host)) == Some(RAID_ALARM_BLOCK) {
            let _ = level.set_block_property(
                host,
                pos,
                "lit",
                if lit { "true" } else { "false" },
                BlockUpdateFlags::CLIENTS,
            );
        }
    }

    if time % 5 != 0 {
        return;
    }
    let mut snap = gather_snapshot(&*host, level, time);
    snap.visuals.extend(electric_lanterns);

    // 1. Keep burning colonists flagged on fire for Sunrise Extras dynamic lights.
    for uuid in snap.burning {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            let _ = e.set_remaining_fire_ticks(host, FIRE_KEEPALIVE_TICKS);
        }
    }

    // 2. Sync colonist offhand light items only on change, never clobbering a non-light offhand item.
    if let Ok(mut guard) = LAST_OFFHAND.lock() {
        let map = guard.get_or_insert_with(HashMap::new);
        let live: std::collections::HashSet<u128> = snap.offhands.iter().map(|(u, _)| *u).collect();
        map.retain(|u, _| live.contains(u));
        for (uuid, want) in snap.offhands {
            let seen = map.get(&uuid).copied();
            if seen == Some(want) {
                continue;
            }
            let prev = seen.flatten();
            let Some(living) = level.entity_by_uuid(&*host, EntityUuid(uuid)).and_then(|e| host.living(e)) else {
                continue;
            };
            let current_id = living
                .with_equipment(&*host, EquipmentSlot::OffHand, |v| v.project())
                .flatten()
                .and_then(|st| st.item().id(&*host).map(str::to_owned));
            let changed = match want {
                Some(item) => {
                    // Equip only if offhand is empty or already holds a light we manage.
                    let can_replace = current_id.is_none()
                        || current_id.as_deref() == prev
                        || current_id.as_deref().is_some_and(|id| lights::item_light_level(id) > 0);
                    if can_replace {
                        let stack = Identifier::parse(item)
                            .ok()
                            .and_then(|id| host.item_key(&id))
                            .and_then(|key| ItemStack::new(key, 1));
                        living.set_equipment(host, EquipmentSlot::OffHand, stack).is_ok()
                    } else {
                        false
                    }
                }
                None => {
                    // A colonist's off-hand light is always ours, also one saved before a restart.
                    if current_id.as_deref().is_some_and(|id| lights::item_light_level(id) > 0) {
                        living.set_equipment(host, EquipmentSlot::OffHand, None).is_ok()
                    } else {
                        true
                    }
                }
            };
            if changed {
                map.insert(uuid, want);
            }
        }
    }

    // 3. Send visual lights packet to clients only when quantized light set changed (or every 100 ticks).
    let Some(token) = TOKEN.get() else { return };
    let mut sig: Vec<([i32; 3], u8, u8, u32)> = snap
        .visuals
        .iter()
        .map(|l| {
            let (q, k, lvl, rgb) = l.quantized_key();
            (q, kind_to_u8(k), lvl, rgb)
        })
        .collect();
    sig.sort_unstable();
    let Ok(mut last) = LAST_SENT.lock() else { return };
    let changed = last.as_ref().is_none_or(|(en, fl, prev, dark, at)| {
        *en != snap.enabled || *fl != snap.flicker || *prev != sig || *dark != snap.skies || time >= at + 100 || time < *at
    });
    if changed {
        let frame = LightFrame {
            enabled: snap.enabled,
            flicker: snap.flicker,
            sources: if snap.enabled {
                snap.visuals.iter().map(WireLight::from).collect()
            } else {
                Vec::new()
            },
            skies: snap.skies.clone(),
        };
        if let Err(e) = token.send_to_all(host, &frame) {
            log::warn!("foundry: dynamic lights not sent: {e:?}");
        }
        *last = Some((snap.enabled, snap.flicker, sig, snap.skies, time));
    }
}

/// Client: pushes ranked `ColoredLight` sources into Sunrise's `VisualsEvent`.
/// Client-local only; never touches server `state`.
pub fn visuals(host: &dyn ClientHost, event: &mut VisualsEvent<'_>) {
    let Some(frame) = CLIENT_LIGHTS.lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    if !frame.enabled || frame.sources.is_empty() {
        return;
    }
    let Some(viewer) = host.local_player().and_then(|p| p.body(host)).and_then(|body| body.entity().position(host)) else {
        return;
    };
    let time_secs = CLIENT_START.get_or_init(Instant::now).elapsed().as_secs_f32();
    let decoded: Vec<DynamicLight> = frame.sources.iter().map(DynamicLight::from).collect();
    for l in lights::rank_visual_lights(&decoded, viewer, VISUAL_MAX_DIST, VISUAL_LIGHT_CAP) {
        let anim = lights::animate_visual_light(l, time_secs, frame.flicker);
        event.lights.push(ColoredLight::new(anim.pos, anim.rgb, anim.radius, anim.intensity));
    }
}

/// Client: snapshots active skies and their grounds once for reuse across a tick.
fn sky_snapshot() -> Option<(Vec<WireSky>, Vec<Ground>)> {
    let guard = CLIENT_LIGHTS.lock().ok()?;
    let skies = guard.as_ref().filter(|f| !f.skies.is_empty())?.skies.clone();
    let grounds = skies.iter().map(WireSky::ground).collect();
    Some((skies, grounds))
}

fn sky_at<'a>(skies: &'a [WireSky], grounds: &[Ground], at: [f64; 3]) -> Option<&'a WireSky> {
    event_scope::owner_of(grounds, [at[0].floor() as i32, at[2].floor() as i32]).map(|i| &skies[i])
}

/// Client: the settlement sky over `at`. Touches no server state.
fn sky_over(at: [f64; 3]) -> Option<WireSky> {
    let (skies, grounds) = sky_snapshot()?;
    sky_at(&skies, &grounds, at).cloned()
}

/// Client: whether the ash particle pass should skip this tick (paused or `/tick freeze`).
fn ash_tick_should_skip(paused: bool, game_time: Option<i64>) -> bool {
    if paused {
        return true;
    }
    let Some(now) = game_time.filter(|&t| t >= 0) else {
        return true;
    };
    LAST_ASH_GAME_TIME.swap(now, Ordering::Relaxed) == now
}

/// Client: the percent of the fog's light left over `camera` by an eclipse, haze or ash.
pub(crate) fn fog_light(camera: [f64; 3]) -> u8 {
    sky_over(camera).map_or(100, |sky| sky.light)
}

/// Client: whether toxic ash falls at `at`.
pub(crate) fn ash_over(at: [f64; 3]) -> bool {
    sky_over(at).is_some_and(|sky| sky.ash)
}

/// Where the ash flakes of one client tick may drift around `here`.
fn ash_flakes(here: [f64; 3], tick: u64) -> [[f64; 3]; ASH_FLAKES] {
    let mut rng = Rng::new(tick.wrapping_mul(0x9E37_79B9));
    std::array::from_fn(|_| {
        let mut around = |low: f64, high: f64| low + f64::from(rng.f32()) * (high - low);
        [here[0] + around(-ASH_REACH, ASH_REACH), here[1] + around(0.0, 10.0), here[2] + around(-ASH_REACH, ASH_REACH)]
    })
}

/// Client `client_tick_post`: toxic ash drifts down wherever the sky is open around the player.
pub fn client_tick(host: &mut dyn ClientHost) {
    if host.is_paused() {
        return;
    }
    let Some(&key) = ASH.get() else { return };
    let Some(player) = host.local_player() else { return };
    let h: &dyn Host = &*host;
    let Some(level) = player.level(h) else { return };
    if ash_tick_should_skip(false, level.game_time(h)) {
        return;
    }
    let Some(here) = player.body(&*host).and_then(|b| b.entity().position(&*host)) else { return };
    if player.dimension(h).is_none_or(|d| d.to_string() != DIMENSION) {
        return;
    }
    let Some((skies, grounds)) = sky_snapshot() else { return };
    if !sky_at(&skies, &grounds, here).is_some_and(|s| s.ash) {
        return;
    }
    let tick = ASH_TICK.fetch_add(1, Ordering::Relaxed);
    let open = ash_flakes(here, tick)
        .into_iter()
        .filter(|p| sky_at(&skies, &grounds, *p).is_some_and(|s| s.ash) && level.can_see_sky(h, p.map(|c| c.floor() as i32)) == Some(true));
    let flake = ParticleOptions::simple(key);
    for at in open.collect::<Vec<_>>() {
        let _ = host.add_particle(&flake, at, [0.0; 3]);
    }
}

/// Client: an eclipse, haze or ash dims the fog and horizon; the SDK has no setter for the sky itself.
pub fn fog_color(host: &dyn ClientHost, event: &mut ComputeFogColorEvent<'_>) {
    let light = fog_light(event.camera);
    if light >= 100 {
        return;
    }
    let h: &dyn Host = host;
    if host.local_player().and_then(|p| p.dimension(h)).is_none_or(|d| d.to_string() != DIMENSION) {
        return;
    }
    for c in event.rgb.iter_mut() {
        *c *= f32::from(light) / 100.0;
    }
}

/// Clears client and server caches (tests and world unload).
pub fn reset() {
    if let Ok(mut g) = CLIENT_LIGHTS.lock() {
        *g = None;
    }
    if let Ok(mut g) = LAST_OFFHAND.lock() {
        *g = None;
    }
    if let Ok(mut g) = LAST_SENT.lock() {
        *g = None;
    }
    if let Ok(mut g) = ELECTRIC_LANTERN_LIGHTS.lock() {
        g.clear();
    }
    let _ = take_notes();
    if let Ok(mut g) = PENDING_ALARM_LIT.lock() {
        g.clear();
    }
    LAST_ASH_GAME_TIME.store(-1, Ordering::Relaxed);
}

/// Test helper: the client state an eclipse over the camp at `center` leaves.
#[cfg(test)]
pub(crate) fn test_client_eclipse(center: [i32; 2]) {
    if let Ok(mut g) = CLIENT_LIGHTS.lock() {
        *g = Some(LightFrame { skies: vec![WireSky { x: center[0], z: center[1], heart_x: center[0] >> 4, heart_z: center[1] >> 4, radius: 4, light: ECLIPSE_FOG, ash: false }], ..LightFrame::default() });
    }
}

/// Test helper: populates client-local lights and exercises the ranking path without touching server `state`.
#[cfg(test)]
pub(crate) fn test_client_visuals_rank(sources: Vec<DynamicLight>, viewer: [f64; 3]) -> Vec<ColoredLight> {
    let frame = LightFrame {
        enabled: true,
        flicker: true,
        sources: sources.iter().map(WireLight::from).collect(),
        skies: Vec::new(),
    };
    if let Ok(mut g) = CLIENT_LIGHTS.lock() {
        *g = Some(frame);
    }
    let Some(stored) = CLIENT_LIGHTS.lock().ok().and_then(|g| g.clone()) else {
        return Vec::new();
    };
    let decoded: Vec<DynamicLight> = stored.sources.iter().map(DynamicLight::from).collect();
    lights::rank_visual_lights(&decoded, viewer, VISUAL_MAX_DIST, VISUAL_LIGHT_CAP)
        .into_iter()
        .map(|l| ColoredLight::new(l.pos, l.rgb, l.radius, l.intensity))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toxic_ash_drifts_and_dims_the_horizon_over_the_struck_land_only() {
        let _q = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut camp = Camp::new(1, "Ashford", [0, 64, 0]);
        assert!(wire_skies(std::slice::from_ref(&camp), 1_000).is_empty());
        camp.trade.events.ash.start(1_000, 5_000);
        let skies = wire_skies(std::slice::from_ref(&camp), 1_000);
        assert_eq!((skies.len(), skies[0].ash, skies[0].light), (1, true, HAZE_FOG));
        *CLIENT_LIGHTS.lock().unwrap() = Some(LightFrame { skies, ..LightFrame::default() });
        assert!(ash_over([5.0, 66.0, 5.0]) && !ash_over([2_000.0, 66.0, 0.0]));
        assert_eq!((fog_light([5.0, 66.0, 5.0]), fog_light([2_000.0, 66.0, 0.0])), (HAZE_FOG, 100));
        let here = [5.0, 64.0, -3.0];
        for at in ash_flakes(here, 7) {
            assert!((at[0] - here[0]).abs() <= ASH_REACH && (at[2] - here[2]).abs() <= ASH_REACH && (0.0..=10.0).contains(&(at[1] - here[1])));
        }
        assert_ne!(ash_flakes(here, 7), ash_flakes(here, 8));
        reset();
        // Paused or frozen ticks must not enqueue ash particles.
        assert!(ash_tick_should_skip(true, Some(10)));
        assert!(ash_tick_should_skip(false, None));
        assert!(!ash_tick_should_skip(false, Some(10)));
        assert!(ash_tick_should_skip(false, Some(10)));
        assert!(!ash_tick_should_skip(false, Some(11)));
        reset();
    }
}
