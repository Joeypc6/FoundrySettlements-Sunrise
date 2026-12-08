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

use super::state::with_state;
use super::DIMENSION;
use crate::core::lights::{
    self, BURNING_LEVEL, DynamicLight, LightSourceKind, TORCH_LEVEL, VISUAL_LIGHT_CAP,
    VISUAL_MAX_DIST,
};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const NET_LIGHTS: &str = "foundry_settlements:lights";
const FIRE_KEEPALIVE_TICKS: i32 = 40;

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

#[derive(Wire, Clone, Debug, Default, PartialEq)]
struct LightFrame {
    enabled: bool,
    sources: Vec<WireLight>,
}

static TOKEN: OnceLock<ToClient<LightFrame>> = OnceLock::new();
static CLIENT_LIGHTS: Mutex<Option<LightFrame>> = Mutex::new(None);
static LAST_OFFHAND: Mutex<Option<HashMap<u128, Option<&'static str>>>> = Mutex::new(None);
static LAST_SENT: Mutex<Option<(bool, Vec<([i32; 3], u8, u8, u32)>, u64)>> = Mutex::new(None);

fn kind_to_u8(k: LightSourceKind) -> u8 {
    match k {
        LightSourceKind::BurningEntity => 0,
        LightSourceKind::BurningBuilding => 1,
        LightSourceKind::RaiderTorch => 2,
        LightSourceKind::CarriedLantern => 3,
        LightSourceKind::CarriedTorch => 4,
        LightSourceKind::CarriedSoul => 5,
        LightSourceKind::CarriedItem => 6,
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
        _ => LightSourceKind::CarriedItem,
    }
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
}

/// Snapshot gathered under `with_state`, then applied to host/network after state is released.
struct SyncSnapshot {
    enabled: bool,
    visuals: Vec<DynamicLight>,
    offhands: Vec<(u128, Option<&'static str>)>,
    burning: Vec<u128>,
}

fn gather_snapshot(host: &dyn ServerHost, level: LevelRef) -> SyncSnapshot {
    with_state(|s| {
        let enabled = s.rules.lights_dynamic;
        let mut visuals = Vec::new();
        let mut offhands = Vec::new();
        let mut burning = Vec::new();
        for camp in &s.camps {
            for c in &camp.colonists {
                let Some(e) = level.entity_by_uuid(host, EntityUuid(c.uuid)) else {
                    continue;
                };
                offhands.push((c.uuid, if enabled { c.carried_light_item } else { None }));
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
            if enabled {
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
            visuals,
            offhands,
            burning,
        }
    })
}

/// Server: syncs carried light offhands (on change), burning fire ticks, and client visual lights
/// (on change, plus every 5 s for late joiners). Runs outside `with_state`.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    if time % 5 != 0 {
        return;
    }
    let snap = gather_snapshot(&*host, level);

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
            let prev = map.get(&uuid).copied().flatten();
            if prev == want {
                continue;
            }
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
                    // Clear only if offhand still holds the light item we equipped.
                    if prev.is_some() && current_id.as_deref() == prev {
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
    let changed = last.as_ref().is_none_or(|(en, prev, at)| {
        *en != snap.enabled || *prev != sig || time >= at + 100 || time < *at
    });
    if changed {
        let frame = LightFrame {
            enabled: snap.enabled,
            sources: if snap.enabled {
                snap.visuals.iter().map(WireLight::from).collect()
            } else {
                Vec::new()
            },
        };
        if let Err(e) = token.send_to_all(host, &frame) {
            log::warn!("foundry: dynamic lights not sent: {e:?}");
        }
        *last = Some((snap.enabled, sig, time));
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
    let Some(viewer) = host.local_player().and_then(|p| p.entity().position(host)) else {
        return;
    };
    let decoded: Vec<DynamicLight> = frame.sources.iter().map(DynamicLight::from).collect();
    for l in lights::rank_visual_lights(&decoded, viewer, VISUAL_MAX_DIST, VISUAL_LIGHT_CAP) {
        event.lights.push(ColoredLight::new(l.pos, l.rgb, l.radius, l.intensity));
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
}

/// Test helper: populates client-local lights and exercises the ranking path without touching server `state`.
#[cfg(test)]
pub(crate) fn test_client_visuals_rank(sources: Vec<DynamicLight>, viewer: [f64; 3]) -> Vec<ColoredLight> {
    let frame = LightFrame {
        enabled: true,
        sources: sources.iter().map(WireLight::from).collect(),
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
