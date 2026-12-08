//! KIDNAP K7b: world adapter and hooks for rumour carriers ("?"), letter delivery on right-click,
//! and betrayed sleeper entities (`specs/KIDNAP.md` §6.2).
//!
//! Re-entrancy: `living_death` only inspects entity tags and queues [`Note`] onto `state::defer`
//! without locking `STATE`. `interact` uses `state::try_with_state` and fails closed when `STATE`
//! is held.

use super::lang::{lit, text};
use super::state::{self, Deferred};
use super::DIMENSION;
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::events::Role;
use crate::core::raids::{self, Spawn};
use crate::core::rumour::{self, Note};
use crate::core::screens::Screen;
use crate::core::Pos;
use crate::tr;
use mod_api::*;

/// Tag carried by a hostile raider spawned when a returned sleeper betrays the colony.
pub const BETRAYED_TAG: &str = "foundry_sleeper_betrayal";

fn camp_tag(center: Pos) -> String {
    format!("foundry_sleeper_camp:{}_{}", center[0], center[2])
}

fn record_tag(record_id: u32) -> String {
    format!("foundry_sleeper_rec:{record_id}")
}

/// Spawns a tagged hostile raider for a betrayed sleeper with their visible name.
pub fn spawn_betrayed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    camp_center: Pos,
    record_id: u32,
    name: &str,
    spawn: &Spawn,
) -> Option<u128> {
    let spawned = super::raiders::spawn(host, level, spawn);
    let uuid = *spawned.first()?;
    let ctag = camp_tag(camp_center);
    let rtag = record_tag(record_id);
    for &u in &spawned {
        if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(u)) {
            let _ = entity.set_custom_name(host, Some(lit(name)));
            let _ = entity.set_custom_name_visible(host, true);
            let _ = entity.add_tag(host, BETRAYED_TAG);
            let _ = entity.add_tag(host, &ctag);
            let _ = entity.add_tag(host, &rtag);
        }
    }
    Some(uuid)
}

/// Keeps the visible "?" prefix on any active rumour carrier's nameplate (lead trader, traveller,
/// or messenger), and restores their normal name once the letter has been delivered.
pub fn sync_carrier_marks(host: &mut dyn ServerHost, level: LevelRef, camp: &Camp) {
    if let Some(c) = camp.trade.caravan.as_ref() {
        if let Some(ent) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) {
            let marked = rumour::is_carrier(camp, c.uuid);
            let label = if marked { lit(format!("? {}", c.name)) } else { lit(&c.name) };
            let _ = ent.set_custom_name(host, Some(label));
            let _ = ent.set_custom_name_visible(host, true);
        }
    }
    if let Some(v) = camp.visitor.as_ref() {
        if let Some(ent) = level.entity_by_uuid(&*host, EntityUuid(v.uuid)) {
            let marked = rumour::is_carrier(camp, v.uuid);
            let label = if marked {
                lit(format!("? {} (traveller)", v.name))
            } else {
                tr!("message.foundry_settlements.traveller_name", "%s (traveller)", &v.name)
            };
            let _ = ent.set_custom_name(host, Some(label));
            let _ = ent.set_custom_name_visible(host, true);
        }
    }
    for g in &camp.trade.guests {
        if matches!(g.role, Role::Messenger) {
            if let Some(ent) = level.entity_by_uuid(&*host, EntityUuid(g.uuid)) {
                let marked = rumour::is_carrier(camp, g.uuid);
                let label = if marked { lit(format!("? {}", g.name)) } else { lit(&g.name) };
                let _ = ent.set_custom_name(host, Some(label));
                let _ = ent.set_custom_name_visible(host, true);
            }
        }
    }
}

/// `entity_interact`: right-clicking a carrier holding a rumour delivers the letter into K7a's
/// reveal and opens `Screen::Letter(record_id)`. Uses `try_with_state` and fails closed.
pub fn interact(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let id = u32::try_from(event.entity).ok()?;
    let entity = host.entity(id)?;
    let uuid = entity.uuid(host)?;
    let player = host.players().acting_player()?;
    let player_uuid = player.uuid();
    let (now, world_seed) = host
        .level(DIMENSION)
        .map(|l| (l.game_time(&*host).unwrap_or(0).max(0) as u64, l.seed(&*host).unwrap_or(0) as u64))
        .unwrap_or((0, 0));

    let outcome = state::try_with_state(|s| {
        let Some(camp_idx) = s.camps.iter().position(|c| rumour::is_carrier(c, uuid)) else {
            return None;
        };
        let claims: Vec<Claim> = s.camps.iter().map(Claim::of).collect();
        let camp = &mut s.camps[camp_idx];
        let camp_key = (camp.owner, camp.name.clone());
        let res = rumour::deliver_by_carrier_with_claims(camp, uuid, player_uuid, world_seed, now, |p| {
            claims.iter().any(|cl| cl.holds(p))
        });
        if res.is_ok() {
            s.dirty = true;
        }
        Some((camp_key, res))
    });

    match outcome {
        None => Some(InteractionResult::Pass),
        Some(None) => None,
        Some(Some((camp_key, Ok((record_id, msg))))) => {
            let _ = player.tell(host, text(&msg));
            let _ = super::screens::open_in(host, player, camp_key, Screen::Letter(record_id));
            Some(InteractionResult::Success)
        }
        Some(Some((_, Err(msg)))) => {
            let _ = player.tell(host, text(&msg));
            Some(InteractionResult::Fail)
        }
    }
}

/// `living_death`: defers betrayed sleeper raider death handling. Never locks `STATE`.
pub fn living_death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if raids::raider(event.kind).is_none() {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    if !entity.tags(&*host).is_some_and(|t| t.contains(BETRAYED_TAG)) {
        return;
    }
    let Some(uuid) = entity.uuid(host) else { return };
    note(Note::BetrayedDied { uuid });
}

/// Queues a rumour/sleeper hook note for the next level tick (safe while `STATE` is held).
pub fn note(note: Note) {
    state::defer(Deferred::Rumour(note));
}

/// Applies a deferred rumour/sleeper note on the level tick with `STATE` free.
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
        Note::BetrayedDied { uuid } => {
            state::try_with_state(|s| {
                if s.camps.iter_mut().any(|c| rumour::on_betrayed_died(c, uuid, now)) {
                    s.dirty = true;
                }
            });
        }
    }
}
