//! KIDNAP K7a: world adapter and hooks for prison outpost guards and captive entities (`specs/KIDNAP.md` §6.2).
//!
//! Re-entrancy: `joined` and `living_death` only inspect entity tags and queue [`Note`] onto
//! `state::defer` — they never lock `STATE`. `interact` uses `state::try_with_state` and fails
//! closed when `STATE` is held.

use super::lang::{lit, text};
use super::state::{self, Deferred};
use super::{COLONIST, DIMENSION};
use crate::core::prison_camp::{self, Note};
use crate::core::raids::{self, Spawn};
use crate::core::{Pos, Vec3};
use mod_api::*;

/// Tag carried by every outpost guard and captive entity so reloads/stale chunks can discard orphans.
pub const OUTPOST_TAG: &str = "foundry_outpost";
/// Tag identifying an outpost guard raider.
pub const OUTPOST_GUARD_TAG: &str = "foundry_outpost_guard";
/// Tag identifying a held or escorted outpost captive entity.
pub const OUTPOST_CAPTIVE_TAG: &str = "foundry_outpost_captive";

fn camp_tag(center: Pos) -> String {
    format!("foundry_outpost_camp:{}_{}", center[0], center[2])
}

fn record_tag(record_id: u32) -> String {
    format!("foundry_outpost_rec:{record_id}")
}

/// Spawns a tagged outpost guard with `raid_mods` gear and stats via `engine::raiders::spawn`.
pub fn spawn_guard(host: &mut dyn ServerHost, level: LevelRef, camp_center: Pos, record_id: u32, spawn: &Spawn) -> Option<u128> {
    let spawned = super::raiders::spawn(host, level, spawn);
    let uuid = *spawned.first()?;
    let ctag = camp_tag(camp_center);
    let rtag = record_tag(record_id);
    for &u in &spawned {
        if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(u)) {
            let _ = entity.add_tag(host, OUTPOST_TAG);
            let _ = entity.add_tag(host, OUTPOST_GUARD_TAG);
            let _ = entity.add_tag(host, &ctag);
            let _ = entity.add_tag(host, &rtag);
        }
    }
    Some(uuid)
}

/// Spawns a tagged captive `foundry_settlements:colonist` entity in the cage (no AI, no trading,
/// persistent, locator bar transmit range 512).
pub fn spawn_captive(
    host: &mut dyn ServerHost,
    level: LevelRef,
    camp_center: Pos,
    record_id: u32,
    name: &str,
    at: Vec3,
    downed: bool,
) -> Option<u128> {
    let entity = level.spawn_mob(host, COLONIST, at, SpawnReason::Event)?;
    let uuid = entity.uuid(host)?;
    let _ = entity.set_custom_name(host, Some(lit(name)));
    let _ = entity.set_custom_name_visible(host, true);
    if let Some(m) = host.merchant(entity) {
        let _ = m.set_profession(host, "minecraft:nitwit");
    }
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_persistence_required(host);
        let _ = mob.set_no_ai(host, true);
    }
    if downed {
        let _ = entity.set_pose(host, Pose::Swimming, true);
    }
    let _ = entity.add_tag(host, OUTPOST_TAG);
    let _ = entity.add_tag(host, OUTPOST_CAPTIVE_TAG);
    let _ = entity.add_tag(host, &camp_tag(camp_center));
    let _ = entity.add_tag(host, &record_tag(record_id));
    super::markers::mark_captive_entity(host, entity);
    Some(uuid)
}

/// Enables (`free = true`) or disables AI on a captive entity when freed for escort.
pub fn set_captive_free(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, free: bool) {
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_no_ai(host, !free);
    }
    if free {
        let _ = entity.set_pose(host, Pose::Standing, false);
    }
}

/// Removes all outpost tags from an entity once it rejoins the colony roster.
pub fn clear_tags(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
    let tags: Vec<String> = entity
        .tags(&*host)
        .map(|ts| {
            ts.iter_utf16()
                .map(String::from_utf16_lossy)
                .filter(|t| t.starts_with(OUTPOST_TAG))
                .collect()
        })
        .unwrap_or_default();
    for tag in tags {
        let _ = entity.remove_tag(host, &tag);
    }
}

/// `entity_join_level`: defers stale-entity validation for any entity tagged `foundry_outpost`.
/// Never locks `STATE` (may fire synchronously from our own `spawn_mob` while `STATE` is held).
pub fn joined(host: &dyn Host, entity: EntityRef, kind: &str) {
    if kind != COLONIST && raids::raider(kind).is_none() {
        return;
    }
    if entity.tags(host).is_some_and(|t| t.contains(OUTPOST_TAG)) {
        note(Note::Joined { entity: entity.id().get() });
    }
}

/// `living_death`: defers guard and captive death handling. Never locks `STATE`.
pub fn living_death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.kind != COLONIST && raids::raider(event.kind).is_none() {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    let (is_guard, is_captive) = match entity.tags(&*host) {
        Some(tags) if tags.contains(OUTPOST_TAG) => (tags.contains(OUTPOST_GUARD_TAG), tags.contains(OUTPOST_CAPTIVE_TAG)),
        _ => return,
    };
    let Some(uuid) = entity.uuid(host) else { return };
    if is_guard {
        note(Note::GuardDied { uuid });
    } else if is_captive {
        note(Note::CaptiveDied { uuid });
    }
}

/// `entity_interact`: right-clicking an outpost captive frees them when `guards == 0` and the
/// player has `AccessHuts` (and is not a spectator). Uses `try_with_state` and fails closed.
pub fn interact(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(id)?;
    let is_captive = entity.tags(&*host).is_some_and(|t| t.contains(OUTPOST_CAPTIVE_TAG));
    if !is_captive {
        return None;
    }
    let uuid = entity.uuid(host)?;
    let player = host.players().acting_player()?;
    let player_uuid = player.uuid();
    let is_spectator = player.game_mode(&*host) == Some(GameMode::Spectator);
    let outcome = state::try_with_state(|s| {
        for camp in &mut s.camps {
            if camp.outpost_sites.iter().any(|site| site.captive_entity == Some(uuid)) {
                let res = prison_camp::try_free_captive(camp, player_uuid, is_spectator, uuid);
                if res.is_ok() {
                    s.dirty = true;
                }
                return Some(res);
            }
        }
        None
    });
    match outcome {
        None => {
            // STATE is held: fail closed without re-entering.
            Some(InteractionResult::Pass)
        }
        Some(None) => None,
        Some(Some(Ok((_, msg)))) => {
            if let Some(level) = host.level(DIMENSION) {
                set_captive_free(host, level, uuid, true);
            }
            let _ = player.tell(host, text(&msg));
            Some(InteractionResult::Success)
        }
        Some(Some(Err(msg))) => {
            let _ = player.tell(host, text(&msg));
            Some(InteractionResult::Fail)
        }
    }
}

/// Queues an outpost hook note for the next level tick (safe while `STATE` is held).
pub fn note(note: Note) {
    state::defer(Deferred::PrisonCamp(note));
}

/// Applies a deferred outpost note on the level tick with `STATE` free.
pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    if state::try_with_state(|s| s.loaded) != Some(true) {
        return self::note(note.clone());
    }
    let now = host
        .level(DIMENSION)
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0)
        .max(0) as u64;
    match *note {
        Note::Joined { entity } => {
            let Some(ent) = host.entity(entity) else { return };
            if !ent.tags(&*host).is_some_and(|t| t.contains(OUTPOST_TAG)) {
                return;
            }
            let Some(uuid) = ent.uuid(host) else { return };
            let known = state::try_with_state(|s| prison_camp::is_known_entity(&s.camps, uuid));
            if known == Some(false) {
                let _ = ent.discard(host);
            }
        }
        Note::GuardDied { uuid } => {
            state::try_with_state(|s| {
                if s.camps.iter_mut().any(|c| prison_camp::on_guard_died(c, uuid)) {
                    s.dirty = true;
                }
            });
        }
        Note::CaptiveDied { uuid } => {
            state::try_with_state(|s| {
                if s.camps.iter_mut().any(|c| prison_camp::on_captive_died(c, uuid, now)) {
                    s.dirty = true;
                }
            });
        }
    }
}
