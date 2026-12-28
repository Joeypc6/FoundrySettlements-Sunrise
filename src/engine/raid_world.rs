//! RAIDS R2: the raid runtime's world side: who is online, the biome, raiders in the level, horns, the
//! boss bar, and the raider events the hooks saw.

use crate::core::raid_run;
use crate::core::raiders::unit_id;
use crate::core::raids::{Bar, Biome, Note, Spawn};
use crate::core::{Pos, Vec3};
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Marks what a raid spawned: one that is on no roster any more is discarded when it loads.
pub const RAID_TAG: &str = "foundry_raid";
const BAR_PREFIX: &str = "foundry_settlements:raid/";
/// The bar's value is its progress in thousandths.
const BAR_MAX: i32 = 1000;

static BARS_SWEPT: AtomicBool = AtomicBool::new(false);

pub fn any_online(host: &dyn ServerHost, players: &[u128]) -> bool {
    players.iter().any(|&p| host.player(p).is_some())
}

/// The players of `players` in this level's claim around `heart`, spectators left out.
pub fn colony_players(host: &dyn ServerHost, level: LevelRef, players: &[u128], heart: Pos, chunks: i32) -> u32 {
    use crate::core::claims::chunk;
    let home = chunk(heart);
    players
        .iter()
        .filter(|&&p| {
            let Some(player) = host.player(p) else { return false };
            if player.level(host) != Some(level) || player.game_mode(host) == Some(GameMode::Spectator) {
                return false;
            }
            player.body(host).and_then(|b| b.entity().position(host)).is_some_and(|at| {
                let c = chunk([at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]);
                (c[0] - home[0]).abs() <= chunks && (c[1] - home[1]).abs() <= chunks
            })
        })
        .count() as u32
}

/// The biome tags at `p` the culture table reads.
pub fn biome(host: &dyn Host, level: LevelRef, p: Pos) -> Biome {
    let Some(here) = level.biome_at(host, p) else { return Biome::default() };
    let Ok(registry) = Identifier::parse("minecraft:worldgen/biome") else { return Biome::default() };
    let tagged = |tag: &str| {
        let Ok(tag) = Identifier::parse(tag) else { return false };
        matches!(host.tags().registry_tag(&registry, &tag), TagMembers::Members(m) if m.iter().any(|id| id.as_str() == here))
    };
    Biome { taiga: tagged("minecraft:is_taiga"), desert: tagged("minecraft:has_structure/desert_pyramid"), jungle: tagged("minecraft:is_jungle") }
}

/// A raid's raider (and rider) in the level, marked as the raid's.
pub fn spawn(host: &mut dyn ServerHost, level: LevelRef, raider: &Spawn) -> Vec<u128> {
    let spawned = super::raiders::spawn(host, level, raider);
    for &uuid in &spawned {
        if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            let _ = entity.add_tag(host, RAID_TAG);
        }
    }
    spawned
}

pub fn pos(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Option<Vec3> {
    level.entity_by_uuid(host, EntityUuid(uuid))?.position(host)
}

pub fn remove(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        let _ = entity.discard(host);
    }
}

pub fn glow(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        let _ = entity.set_glowing(host, true);
    }
}

pub fn sound(host: &mut dyn ServerHost, players: &[u128], sound: &str) {
    for &uuid in players {
        if let Some(player) = host.player(uuid) {
            let _ = player.play_sound(host, sound, SoundSource::Hostile, 1.0, 1.0);
        }
    }
}

fn bar_id(key: (Pos, u64)) -> String {
    let ([x, y, z], started) = key;
    format!("{BAR_PREFIX}{x}_{y}_{z}_{started}")
}

pub fn bar(host: &mut dyn ServerHost, bar: &Bar) {
    let id = bar_id(bar.key);
    let title = super::lang::text(&bar.title);
    let handle = match host.boss_bar(&id) {
        Some(handle) => handle,
        None => match host.create_boss_bar(&id, title.clone()) {
            Ok(Some(handle)) => {
                let _ = handle.set_color(host, BossBarColor::Red);
                let _ = handle.set_overlay(host, BossBarOverlay::Notched10);
                let _ = handle.set_max(host, BAR_MAX);
                handle
            }
            other => {
                log::warn!("foundry: no boss bar {id}: {other:?}");
                return;
            }
        },
    };
    let _ = handle.set_name(host, title);
    let _ = handle.set_value(host, (bar.progress * BAR_MAX as f32).round() as i32);
    for &uuid in &bar.players {
        if let Some(player) = host.player(uuid) {
            let _ = handle.add_player(host, player);
        }
    }
}

pub fn bar_remove(host: &mut dyn ServerHost, key: (Pos, u64)) {
    if let Some(handle) = host.boss_bar(&bar_id(key)) {
        let _ = handle.remove(host);
    }
}

/// Once per server run: boss bars are saved, so one whose raid is gone is taken down.
pub fn sweep_bars(host: &mut dyn ServerHost, camps: &[crate::core::camp::Camp]) {
    if BARS_SWEPT.swap(true, Ordering::Relaxed) {
        return;
    }
    let live: Vec<String> = camps.iter().filter_map(|c| c.raids.active.as_ref().map(|a| bar_id((c.center, a.bar_id())))).collect();
    for handle in host.boss_bars() {
        if handle.id(&*host).is_some_and(|id| id.starts_with(BAR_PREFIX) && !live.contains(&id)) {
            let _ = handle.remove(host);
        }
    }
}

/// `entity_join_level` of a raider or tier extra: it may fire inside our own spawn, so it only notes.
pub fn joined(entity: u32, kind: &str) {
    if unit_id(kind).is_some() {
        note(Note::Joined { entity });
    }
}

/// A hook saw something: it waits for the next level tick (it may run while the state is held).
pub fn note(note: Note) {
    super::state::defer(super::state::Deferred::Raid(note));
}

/// The roster's side of a note, with the state free.
pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    // Before the first tick has loaded the camps there is no roster to ask: the note waits.
    if super::state::try_with_state(|state| state.loaded) != Some(true) {
        return self::note(note.clone());
    }
    match *note {
        // R4 (`raid_damage::apply`) counts the dead and lays the body; its thorns and the constructs' notes are no roster matter either.
        Note::Died { .. } | Note::Thorns { .. } | Note::ShockBurst { .. } | Note::Shocked { .. } | Note::Shell { .. } => {}
        Note::Captured { uuid } => each_camp(|camp| raid_run::captured(camp, uuid)),
        // Only a hit by somebody ends the waiting: not the camp fire, not another raider.
        Note::Hurt { entity, by, .. } => {
            let Some(by) = by.and_then(|id| host.entity(id)) else { return };
            if !ends_waiting(&super::kind_of(host, by), super::animals::table::get(by.id().get()).tamed) {
                return;
            }
            if let Some(uuid) = host.entity(entity).and_then(|e| e.uuid(host)) {
                each_camp(|camp| raid_run::hit(camp, uuid));
            }
        }
        Note::Joined { entity } => {
            let Some(entity) = host.entity(entity) else { return };
            if !entity.tags(&*host).is_some_and(|t| t.contains(RAID_TAG)) {
                return;
            }
            let Some(uuid) = entity.uuid(host) else { return };
            let known = super::state::try_with_state(|state| state.camps.iter().any(|c| raid_run::on_roster(c, uuid) || c.raid_ai.fates.is_down(uuid)));
            if known == Some(false) {
                let _ = entity.discard(host);
            }
        }
    }
}

/// Offers a roster change to the camps until one takes it.
pub(super) fn each_camp(mut change: impl FnMut(&mut crate::core::camp::Camp) -> bool) {
    super::state::try_with_state(|state| {
        if state.camps.iter_mut().any(&mut change) {
            state.dirty = true;
        }
    });
}

/// The server stopped.
pub fn reset() {
    BARS_SWEPT.store(false, Ordering::Relaxed);
}

/// Whether a hit by this kind ends the raiders' waiting: anybody's but another raider's.
fn ends_waiting(by: &str, tamed: bool) -> bool {
    crate::core::raiders::unit_of(by, tamed).is_none()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tamed_ravagers_hit_on_a_raider_ends_the_waiting() {
        assert!(super::ends_waiting("minecraft:ravager", true));
        assert!(!super::ends_waiting("minecraft:ravager", false), "the raid's own ravager is no somebody");
        assert!(!super::ends_waiting("foundry_settlements:barbarian", false));
        assert!(super::ends_waiting("minecraft:player", false));
    }
}
