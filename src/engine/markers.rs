//! KIDNAP K8: `MarkerSink` trait and fallback delivery for captive map markers (`specs/KIDNAP.md` §7).
//!
//! Frontier minimap delivery (`K` markers) reuses `engine/map.rs` and `engine/frontier.rs` directly via
//! `core/map.rs::Colony::captives`. This module owns:
//! - the [`MarkerSink`] trait (called only when a player's visible marker list changes);
//! - the always-on [`FallbackSink`] (lodestone compass to the camp leader once per outpost, plus
//!   `/foundry captive compass <name>`);
//! - the locator bar helper (`minecraft:waypoint_transmit_range` = 512) for built outpost captives.

use super::DIMENSION;
use super::lang::text;
use super::state::with_state;
use crate::core::markers::{self, MapMarker, MarkerTracker};
use mod_api::*;
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Ticks between marker checks; sinks are still called only when a player's list changed.
const EVERY: u64 = 20;
/// Main inventory slot count (hotbar + 3 rows; excludes armour and offhand).
const MAIN_SLOTS: u32 = 36;
/// Locator bar transmit range for a captive entity at a built outpost (`specs/KIDNAP.md` §7).
pub const CAPTIVE_WAYPOINT_RANGE: f64 = 512.0;

/// Delivers a player's visible captive/quest markers. Called only when the list changes.
pub trait MarkerSink {
    /// The player's whole list; called only when it changed.
    fn sync(&mut self, host: &mut dyn ServerHost, player: u128, markers: &[MapMarker]);
}

/// Always-on fallback sink: gives the colony leader a lodestone compass (`tracked: false`) once per
/// revealed outpost when they are online with a free inventory slot.
#[derive(Default)]
pub struct FallbackSink {
    /// `(leader_uuid, marker_id)` pairs that already received their automatic compass.
    given: BTreeSet<(u128, String)>,
    /// Current tick's `(leader_uuid, marker_id)` pairs so only leaders receive the auto-compass.
    leaders: BTreeSet<(u128, String)>,
}

impl FallbackSink {
    fn set_leaders(&mut self, leaders: BTreeSet<(u128, String)>) {
        self.leaders = leaders;
    }

    fn reset(&mut self) {
        self.given.clear();
        self.leaders.clear();
    }
}

impl MarkerSink for FallbackSink {
    fn sync(&mut self, host: &mut dyn ServerHost, player: u128, markers: &[MapMarker]) {
        if markers.is_empty() {
            return;
        }
        let Some(p) = host.players().server_players().into_iter().find(|p| p.uuid() == player) else {
            return;
        };
        for m in markers {
            let key = (player, m.id.clone());
            if !self.leaders.contains(&key) || self.given.contains(&key) {
                continue;
            }
            if give_compass(host, p, m) {
                self.given.insert(key);
            }
        }
    }
}

static TRACKER: Mutex<Option<MarkerTracker>> = Mutex::new(None);
static FALLBACK: Mutex<Option<FallbackSink>> = Mutex::new(None);

fn tracker() -> std::sync::MutexGuard<'static, Option<MarkerTracker>> {
    TRACKER.lock().unwrap_or_else(|e| e.into_inner())
}

fn fallback() -> std::sync::MutexGuard<'static, Option<FallbackSink>> {
    FALLBACK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Builds a lodestone compass (`tracked: false`) pointing at `marker.pos` in `marker.dimension`,
/// named with `marker.label`.
pub fn compass_stack(host: &dyn ServerHost, marker: &MapMarker) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse("minecraft:compass").ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    if let Some(cid) = ComponentId::new("minecraft:lodestone_tracker") {
        let target = Tag::compound([
            ("pos", Tag::IntArray(vec![marker.pos[0], marker.pos[1], marker.pos[2]])),
            ("dimension", Tag::String(marker.dimension.as_str().into())),
        ]);
        let tracker = Tag::compound([("target", target), ("tracked", Tag::Byte(0))]);
        match ItemResource::of(&stack).with_component(host, &cid, tracker) {
            Ok(res) => {
                if let Some(updated) = res.to_stack(1) {
                    stack = updated;
                }
            }
            Err(e) => log::warn!("foundry: minecraft:lodestone_tracker was refused: {e:?}"),
        }
    }
    let _ = stack.set_custom_name(host, Some(&text(&marker.label)));
    Some(stack)
}

/// True when `player` has at least one empty slot in their main inventory (slots 0..36).
pub fn has_free_slot(host: &dyn ServerHost, player: PlayerRef) -> bool {
    player
        .with_inventory(host, |view| view.iter().filter(|(slot, _)| *slot < MAIN_SLOTS).count())
        .is_some_and(|used| used < MAIN_SLOTS as usize)
}

/// Gives `player` a lodestone compass for `marker` if they have a free slot; returns `true` if given.
pub fn give_compass(host: &mut dyn ServerHost, player: PlayerRef, marker: &MapMarker) -> bool {
    if !has_free_slot(&*host, player) {
        return false;
    }
    let Some(stack) = compass_stack(&*host, marker) else {
        return false;
    };
    matches!(player.give_stack(host, stack), Ok(None))
}

/// Sets `minecraft:waypoint_transmit_range` to [`CAPTIVE_WAYPOINT_RANGE`] on a built outpost's captive
/// entity so the vanilla locator bar shows it within 512 blocks (`specs/KIDNAP.md` §7).
pub fn mark_captive_entity(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let Some(living) = host.living(entity) else {
        return false;
    };
    let ok = living.set_attribute_base(host, "minecraft:waypoint_transmit_range", CAPTIVE_WAYPOINT_RANGE);
    if !ok {
        log::warn!("foundry: captive entity has no minecraft:waypoint_transmit_range");
    }
    ok
}

/// The player joined or left: forget what was last delivered so their next sync delivers fresh.
pub fn forget(player: u128) {
    if let Some(t) = tracker().as_mut() {
        t.forget(player);
    }
}

/// The server stopped: clear all marker sync and compass delivery state.
pub fn reset() {
    if let Some(t) = tracker().as_mut() {
        t.reset();
    }
    if let Some(f) = fallback().as_mut() {
        f.reset();
    }
}

/// Server tick entry point: computes each online player's visible markers under `with_state`, then
/// delivers changes to [`FallbackSink`] without holding `STATE`.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % EVERY != 0 || level != host.level(DIMENSION).unwrap_or(level) {
        return;
    }
    let uuids: Vec<u128> = host.players().server_players().into_iter().map(|p| p.uuid()).collect();
    if uuids.is_empty() {
        return;
    }
    let (per_player, leaders): (Vec<(u128, Vec<MapMarker>)>, BTreeSet<(u128, String)>) = with_state(|s| {
        let mut leaders = BTreeSet::new();
        let per = uuids
            .iter()
            .map(|&u| {
                for id in markers::leader_marker_ids(&s.camps, u) {
                    leaders.insert((u, id));
                }
                (u, markers::player_markers(&s.camps, u))
            })
            .collect();
        (per, leaders)
    });
    let mut t_guard = tracker();
    let t = t_guard.get_or_insert_with(MarkerTracker::default);
    let mut f_guard = fallback();
    let sink = f_guard.get_or_insert_with(FallbackSink::default);
    sink.set_leaders(leaders);
    for (uuid, current) in per_player {
        t.sync(uuid, current, |p, ms| sink.sync(host, p, ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_leave_and_stop_hooks_forget_marker_state() {
        let lib = include_str!("../lib.rs").replace('\r', "");
        let hook = |name: &str| {
            let body = &lib[lib.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no {name} hook"))..];
            &body[..body.find("\n    }\n").unwrap()]
        };
        assert!(hook("player_logged_in").contains("engine::markers::forget(event.player)"));
        assert!(hook("player_logged_out").contains("engine::markers::forget(event.player)"));
        assert!(hook("server_stopped").contains("engine::markers::reset()"));
    }

    #[test]
    fn forget_and_reset_clear_tracker_and_fallback() {
        {
            let mut t = tracker();
            let tr = t.get_or_insert_with(MarkerTracker::default);
            let m = MapMarker {
                id: "kidnap-0-0-1".into(),
                pos: [100, 64, 200],
                dimension: markers::OVERWORLD.into(),
                label: crate::line!("marker.foundry_settlements.unknown_camp", "Unknown captive camp"),
                colour: markers::CAPTIVE_COLOR,
                hours_left: 48,
            };
            assert!(tr.sync(7, vec![m], |_, _| {}));
        }
        forget(7);
        {
            let mut t = tracker();
            let tr = t.get_or_insert_with(MarkerTracker::default);
            assert!(!tr.sync(7, Vec::new(), |_, _| {}));
        }
        reset();
    }
}
