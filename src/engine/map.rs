//! The Frontier minimap view (optional, `specs/MAP.md`). The server decides each player's view and sends
//! only that; the client hands it to Frontier through `frontier.rs`.

use super::DIMENSION;
use super::state::with_state;
use crate::core::map::{self as map, Areas, Colony, Discovery, View, Visited};
use crate::core::sites::SeedSet;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

const NET: &str = "foundry_settlements:map";
/// Ticks between checks; a player is sent a view only when it changed.
const EVERY: u64 = 20;

static TO_CLIENT: OnceLock<ToClient<Vec<String>>> = OnceLock::new();
static AREAS: Mutex<Option<Areas>> = Mutex::new(None);
static SENT: Mutex<BTreeMap<u128, View>> = Mutex::new(BTreeMap::new());
static DISCOVERY: Mutex<Option<Discovery>> = Mutex::new(None);

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    let to_client = reg.play_to_client_typed::<Vec<String>>(PayloadId(NET.into()), |parts, cx| {
        let view = map::decode(&parts)?;
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        super::frontier::show(host, &view);
        super::titles::show(&view.areas, view.biome_titles);
        Ok(())
    });
    let _ = TO_CLIENT.set(to_client);
}

fn sent() -> std::sync::MutexGuard<'static, BTreeMap<u128, View>> {
    SENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// The player joined or left: their next view is sent whole.
pub fn forget(player: u128) {
    sent().remove(&player);
}

/// The world closed.
pub fn reset() {
    sent().clear();
    *AREAS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *DISCOVERY.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The structure of `set` that starts in `chunk`, from the generator alone (no chunk is loaded).
pub(super) fn probe(host: &dyn ServerHost, level: LevelRef, set: &SeedSet, chunk: [i32; 2]) -> Option<String> {
    let origin = [chunk[0] * 16, 64, chunk[1] * 16];
    let found = level.find_nearest_structure(host, &format!("#foundry_settlements:{}", set.name), StructureSearch::new(origin, 0))?;
    (crate::core::claims::chunk(found.position) == chunk).then_some(found.structure)
}

/// Server: rebuilds the areas when the claims change, then sends each player their view if it changed.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % EVERY != 0 || level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    let Some(token) = TO_CLIENT.get() else { return };
    let (mut colonies, fires, roster, factions, inhabited, discovery_radius): (Vec<Colony>, Vec<Vec<crate::core::fire::Fire>>, _, _, _, _) =
        with_state(|s| (s.camps.iter().map(|camp| Colony::with_old_dangers(camp, s.rules.old_dangers)).collect(), s.camps.iter().map(|camp| camp.fires.fires.clone()).collect(), s.roster.clone().unwrap_or_default(), s.rules.factions_enabled, s.rules.faction_inhabited_percent, s.rules.map_discovery_radius));
    for (colony, fires) in colonies.iter_mut().zip(fires) {
        colony.fires = map::live_fire_positions(&fires, |pos| {
            level
                .block_state(&*host, pos)
                .and_then(|state| state.block().id(&*host))
                .is_some_and(crate::core::fire_materials::is_fire)
        });
    }
    let players = host.players().server_players();
    let seed = level.seed(&*host);
    let nobody = Visited::new();
    let Ok(mut cache) = AREAS.lock() else { return };
    map::refresh(&mut cache, colonies.iter().map(|c| c.claim.clone()).collect());
    let Some(areas) = cache.as_ref() else { return };
    for player in players {
        let uuid = player.uuid();
        let Some(at) = player.body(&*host).and_then(|body| body.entity().position(&*host)) else { continue };
        let at = at.map(|v| v.floor() as i32);
        if player.level(&*host) == Some(level) {
            with_state(|s| {
                let entry = s.discovered_colonies.entry(uuid).or_default();
                if map::discover_colonies(&colonies, entry, at, discovery_radius) {
                    s.dirty = true;
                }
            });
        }
        if let Some(seed) = seed.filter(|_| factions && player.level(&*host) == Some(level)) {
            let mut seen = with_state(|s| s.visited.get(&uuid).cloned().unwrap_or_default());
            let mut discovery = DISCOVERY.lock().unwrap_or_else(|e| e.into_inner());
            if discovery.get_or_insert_with(Discovery::default).visit_with_radius(uuid, &mut seen, at, time, seed, inhabited, discovery_radius, |set, chunk| probe(&*host, level, set, chunk)) {
                with_state(|s| {
                    s.visited.insert(uuid, seen);
                    s.dirty = true;
                });
            }
        }
        let view = with_state(|s| map::View {
            biome_titles: s.rules.biome_titles,
            ..map::view_with_discovered(areas, &colonies, if factions { &s.visited } else { &nobody }, &s.discovered_colonies, &roster, uuid, at)
        });
        if sent().get(&uuid) == Some(&view) {
            continue;
        }
        let Ok(json) = ::serde_json::to_string(&view) else { continue };
        if let Err(e) = token.send(host, player, &super::chunks(&json, 4000)) {
            log::warn!("foundry: the minimap view wasn't sent: {e:?}");
            continue;
        }
        sent().insert(uuid, view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rejoin_or_a_closed_world_forgets_what_was_sent() {
        sent().insert(7, View::default());
        sent().insert(8, View::default());
        forget(7);
        assert_eq!(sent().keys().copied().collect::<Vec<_>>(), [8]);
        reset();
        assert!(sent().is_empty());
    }

    #[test]
    fn join_leave_and_stop_hooks_forget_what_was_sent() {
        let lib = include_str!("../lib.rs").replace('\r', "");
        let hook = |name: &str| {
            let body = &lib[lib.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no {name} hook"))..];
            &body[..body.find("\n    }\n").unwrap()]
        };
        assert!(hook("player_logged_in").contains("engine::map::forget(event.player)"));
        assert!(hook("player_logged_out").contains("engine::map::forget(event.player)"));
        assert!(hook("server_stopped").contains("engine::map::reset()"));
    }
}
