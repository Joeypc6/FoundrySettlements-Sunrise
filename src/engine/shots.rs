//! Colonist shots the step could not fire inside a host transaction: queued, then fired from the server tick end.

use super::state::{State, try_with_state};
use super::{DIMENSION, world};
use crate::core::{ColonistId, Vec3};
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

/// A shot older than this many ticks is dropped: the target has moved on.
const MAX_AGE: u64 = 10;
const MAX_QUEUED: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QueuedShot {
    pub uuid: u128,
    pub id: ColonistId,
    pub from: Vec3,
    pub velocity: Vec3,
    pub arrow: String,
    pub weapon: String,
    pub wear: i32,
    pub at: u64,
}

static QUEUE: Mutex<Vec<QueuedShot>> = Mutex::new(Vec::new());
static TURRETS: Mutex<Vec<(Vec3, Vec3, u64)>> = Mutex::new(Vec::new());

/// Queues a turret arrow; false when the queue is full.
pub(crate) fn queue_turret(from: Vec3, velocity: Vec3, at: u64) -> bool {
    let mut queue = TURRETS.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() >= MAX_QUEUED {
        return false;
    }
    queue.push((from, velocity, at));
    true
}

fn fire_turrets(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    let shots = std::mem::take(&mut *TURRETS.lock().unwrap_or_else(|e| e.into_inner()));
    for (from, velocity, at) in shots {
        if now.saturating_sub(at) > MAX_AGE {
            continue;
        }
        let nbt = Compound::from([
            (JavaString::from("Motion"), Tag::List(velocity.map(|v| Tag::Double(v.to_bits())).to_vec())),
            (JavaString::from("pickup"), Tag::Byte(0)),
        ]);
        if matches!(level.summon(host, "minecraft:arrow", from, nbt), Ok(Some(_))) {
            level.play_sound(host, "minecraft:block.dispenser.launch", from, SoundSource::Hostile, 1.0, 1.0, None);
        }
    }
}

/// Queues a shot; a colonist's newer shot replaces its older one. False when the queue is full.
pub(crate) fn queue(shot: QueuedShot) -> bool {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    queue.retain(|q| q.uuid != shot.uuid);
    if queue.len() >= MAX_QUEUED {
        return false;
    }
    queue.push(shot);
    true
}

/// The queued shots that are still fresh at `now`; the stale ones are dropped.
pub(crate) fn take(now: u64) -> Vec<QueuedShot> {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *queue).into_iter().filter(|s| now.saturating_sub(s.at) <= MAX_AGE).collect()
}

/// Fires the queued shots outside any transaction, with the full checks of `World::shoot`.
pub(crate) fn fire_queued(host: &mut dyn ServerHost) {
    if !host.transaction_matches(None) {
        return;
    }
    let Some(level) = host.level(DIMENSION) else { return };
    let time = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    fire_turrets(host, level, time);
    super::gear::fire_blasts(host, level);
    let shots = take(time);
    if shots.is_empty() {
        return;
    }
    let hands = host.fake_player(level, super::FAKE_UUID, "FoundryCrew");
    let _ = try_with_state(|state| {
        let State { camps, cargo, creatures, dirty, .. } = state;
        for shot in shots {
            let Some(camp) = camps.iter_mut().find(|c| c.by_uuid(shot.uuid) == Some(shot.id)) else { continue };
            let uuids = HashMap::from([(shot.id, shot.uuid)]);
            let entities: HashMap<_, _> = level.entity_by_uuid(&*host, EntityUuid(shot.uuid)).map(|e| (shot.id, e)).into_iter().collect();
            let mut w = world::SunriseWorld { traversal: Default::default(), host: RefCell::new(&mut *host), level, entities, cargo: &mut *cargo, known: RefCell::new(&mut *creatures), uuids, hands, time, night: false, power: None };
            let result = if crate::core::ranged::is_crossbow(&w, &shot.weapon) {w.fire_crossbow(shot.id, shot.from, shot.velocity, &shot.weapon, shot.wear) } else { w.fire(shot.id, shot.from, shot.velocity, &shot.arrow, &shot.weapon, shot.wear) };
            camp.shot_resolved(shot.id, result);
            *dirty = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(uuid: u128, at: u64) -> QueuedShot {
        QueuedShot { uuid, id: ColonistId(uuid as u32), from: [0.0; 3], velocity: [1.0; 3], arrow: "minecraft:arrow".into(), weapon: "minecraft:bow".into(), wear: 1, at }
    }

    #[test]
    fn queue_keeps_one_shot_per_colonist_drops_stale_and_is_bounded() {
        let _lock = super::super::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = take(0);
        assert!(queue(shot(1, 5)));
        assert!(queue(shot(1, 8)));
        assert!(queue(shot(2, 0)));
        let got = take(12);
        assert_eq!(got.len(), 1, "the newer shot replaced the older, the stale one is gone");
        assert_eq!(got[0].at, 8);
        assert!(take(12).is_empty());
        for u in 0..MAX_QUEUED as u128 { assert!(queue(shot(u, 0))); }
        assert!(!queue(shot(999, 0)));
        assert!(queue(shot(3, 0)), "a colonist already queued may replace its shot when full");
        let _ = take(0);
    }
}
