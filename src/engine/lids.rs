//! Chest and barrel lids open while a colonist takes or puts items, then close.

use crate::core::Pos;
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Ticks a lid stays open after a colonist's last move.
const OPEN_TICKS: u64 = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    /// Chests and shulker boxes move on a block event, which engine 206002f7 ignores from a mod.
    Event,
    /// Barrels show it with their `open` state.
    State,
}

/// How `block` opens, and the stem of its open and close sounds.
fn lid_of(block: &str) -> Option<(Motion, &'static str)> {
    let name = block.strip_prefix("minecraft:")?;
    match name {
        "barrel" => Some((Motion::State, "barrel")),
        "chest" | "trapped_chest" => Some((Motion::Event, "chest")),
        _ if name.ends_with("shulker_box") => Some((Motion::Event, "shulker_box")),
        _ if name.ends_with("copper_chest") => {
            let stem = if name.contains("oxidized") {
                "copper_chest_oxidized"
            } else if name.contains("weathered") {
                "copper_chest_weathered"
            } else {
                "copper_chest"
            };
            Some((Motion::Event, stem))
        }
        _ => None,
    }
}

/// Open lids with the tick each one closes.
static OPEN: Mutex<Vec<(Pos, u64)>> = Mutex::new(Vec::new());

fn queue() -> MutexGuard<'static, Vec<(Pos, u64)>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keeps the lid at `pos` open past `now`; true when it was closed.
fn hold(open: &mut Vec<(Pos, u64)>, pos: Pos, now: u64) -> bool {
    let until = now + OPEN_TICKS;
    match open.iter_mut().find(|(p, _)| *p == pos) {
        Some(entry) => {
            entry.1 = until;
            false
        }
        None => {
            open.push((pos, until));
            true
        }
    }
}

/// Takes the lids due to close, also ones left from a clock that went back.
fn due(open: &mut Vec<(Pos, u64)>, now: u64) -> Vec<Pos> {
    let mut out = Vec::new();
    open.retain(|&(pos, until)| {
        let keep = until > now && until <= now + OPEN_TICKS;
        if !keep {
            out.push(pos);
        }
        keep
    });
    out
}

/// Opens or closes the lid at `pos` with its sound, unless a player has the container open.
fn show(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, open: bool) {
    let Some(block) = level.block_state(&*host, pos).map(|s| s.block()) else {
        return;
    };
    let Some((motion, stem)) = block.id(&*host).and_then(lid_of) else {
        return;
    };
    let watched = host
        .block_entity(level, pos)
        .and_then(|e| e.viewers(&*host))
        .is_some_and(|v| !v.is_empty());
    if watched {
        return;
    }
    match motion {
        Motion::Event => {
            level.block_event(host, pos, block, 1, i32::from(open));
        }
        Motion::State => {
            let value = if open { "true" } else { "false" };
            if let Err(e) =
                level.set_block_property(host, pos, "open", value, BlockUpdateFlags::CLIENTS)
            {
                log::debug!("foundry: barrel lid at {pos:?}: {e:?}");
            }
        }
    }
    let sound = format!(
        "minecraft:block.{stem}.{}",
        if open { "open" } else { "close" }
    );
    let centre = pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, &sound, centre, SoundSource::Blocks, 0.5, 1.0, None);
}

/// A colonist used the container at `pos`: opens its lid for a moment.
pub(super) fn used(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, now: u64) {
    if level
        .block_state(&*host, pos)
        .and_then(|s| s.block().id(&*host).and_then(lid_of))
        .is_none()
    {
        return;
    }
    let fresh = hold(&mut queue(), pos, now);
    if fresh {
        show(host, level, pos, true);
    }
}

pub(super) fn tick(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let closing = due(&mut queue(), now);
    for pos in closing {
        show(host, level, pos, false);
    }
}

pub fn reset() {
    queue().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chests_and_barrels_have_lids_and_other_blocks_do_not() {
        assert_eq!(lid_of("minecraft:chest"), Some((Motion::Event, "chest")));
        assert_eq!(
            lid_of("minecraft:trapped_chest"),
            Some((Motion::Event, "chest"))
        );
        assert_eq!(lid_of("minecraft:barrel"), Some((Motion::State, "barrel")));
        assert_eq!(
            lid_of("minecraft:red_shulker_box"),
            Some((Motion::Event, "shulker_box"))
        );
        assert_eq!(
            lid_of("minecraft:waxed_weathered_copper_chest"),
            Some((Motion::Event, "copper_chest_weathered"))
        );
        assert_eq!(
            lid_of("minecraft:exposed_copper_chest"),
            Some((Motion::Event, "copper_chest"))
        );
        assert_eq!(lid_of("minecraft:furnace"), None);
        assert_eq!(lid_of("test_mod:chest"), None);
    }

    #[test]
    fn a_lid_opens_once_and_closes_after_the_last_use() {
        let mut open = Vec::new();
        let pos = [1, 2, 3];
        assert!(hold(&mut open, pos, 100));
        assert!(!hold(&mut open, pos, 110), "already open");
        assert!(due(&mut open, 110 + OPEN_TICKS - 1).is_empty());
        assert_eq!(due(&mut open, 110 + OPEN_TICKS), vec![pos]);
        assert!(open.is_empty());
        assert!(hold(&mut open, pos, 1_000));
        assert_eq!(
            due(&mut open, 5),
            vec![pos],
            "a clock that went back closes the lid"
        );
    }
}
