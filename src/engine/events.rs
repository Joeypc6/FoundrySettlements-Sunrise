use crate::core::event_registry::{EventRegistry, resource_to_event_id};
use mod_api::*;
use std::io::Read;
use std::sync::{Arc, Mutex};

static CACHE: Mutex<Option<Arc<EventRegistry>>> = Mutex::new(None);

/// Loads every `data/<ns>/foundry_events/*.json` over the shipped defaults.
pub fn load(host: &dyn Host) -> EventRegistry {
    let mut reg = EventRegistry::shipped();
    for id in host.list_resources(PackType::ServerData, "foundry_events", ".json") {
        let Some(event_id) = resource_to_event_id(id.namespace(), id.path()) else { continue };
        let mut text = String::new();
        let ok = host
            .open_resource(PackType::ServerData, &id)
            .ok()
            .flatten()
            .and_then(|mut r| r.read_to_string(&mut text).ok())
            .is_some();
        if !ok {
            log::warn!("foundry: could not read event resource {id}");
            continue;
        }
        // The registry has no resource-pack-only sounds, so those are refused too.
        let sound_known = |sound: &str| host.registry_entry("minecraft:sound_event", sound).is_some();
        if let Err(err) = reg.load_json_checked(&event_id, &text, &sound_known) {
            log::warn!("foundry: skipped invalid event {err}");
        }
    }
    reg
}

pub fn get(host: &dyn Host) -> Arc<EventRegistry> {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(reg) = guard.as_ref() {
        return Arc::clone(reg);
    }
    let reg = Arc::new(load(host));
    *guard = Some(Arc::clone(&reg));
    reg
}

/// Under the Jukebox/Note Blocks slider, so a player can mute letters alone.
pub fn letter_sound(host: &mut dyn ServerHost, players: &[u128], sound: &str) {
    for &uuid in players {
        if let Some(player) = host.player(uuid) {
            let _ = player.play_sound(host, sound, SoundSource::Records, 1.0, 1.0);
        }
    }
}

pub fn reset() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
