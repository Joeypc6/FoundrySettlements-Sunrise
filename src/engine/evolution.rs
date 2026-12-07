//! FACTIONS-EVO WS: what the world feeds the evolution. The hooks only queue (their own locks, never
//! held across a host call); the level tick drains them into today's counters and closes the day.

use super::state::State;
use crate::core::Pos;
use crate::core::claims::{Claim, claimed_by};
use mod_api::{EntityPlaceEvent, ServerHost};
use std::sync::Mutex;

/// The most placements or smelts waiting for one tick.
const QUEUE: usize = 4_096;

static PLACED: Mutex<Vec<Pos>> = Mutex::new(Vec::new());
static SMELTED: Mutex<Vec<Pos>> = Mutex::new(Vec::new());
static KILLED: Mutex<u32> = Mutex::new(0);

fn push(queue: &Mutex<Vec<Pos>>, at: Pos) {
    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < QUEUE {
        q.push(at);
    }
}

/// A player or a colonist placed a block.
pub fn placed(at: Pos) {
    push(&PLACED, at);
}

/// Counts overworld block placements by players or colonists (`FAKE_UUID`) toward industry.
pub fn entity_place(host: &mut dyn ServerHost, event: &EntityPlaceEvent) {
    let Some(placer) = event.placer else { return };
    if super::kind_of(host, placer) != "minecraft:player" {
        return;
    }
    let Some(overworld) = host.level(super::DIMENSION) else { return };
    if placer.level(&*host) != Some(overworld) {
        return;
    }
    placed([event.pos.x, event.pos.y, event.pos.z]);
}

/// Wild vanilla witches, evokers and ravagers do not count unless tagged by a raid.
pub fn counts_for_evolution(kind: &str, has_raid_tag: bool) -> bool {
    crate::core::raids::raider(kind).is_some() || (crate::core::raiders::unit_id(kind).is_some() && has_raid_tag)
}

/// A furnace finished a smelt (no dimension: matched to a claim by x and z).
pub fn smelted(at: Pos) {
    push(&SMELTED, at);
}

/// A faction member died by a player's or colonist's hand.
pub fn killed() {
    let mut n = KILLED.lock().unwrap_or_else(|e| e.into_inner());
    *n = n.saturating_add(1);
}

fn take(queue: &Mutex<Vec<Pos>>) -> Vec<Pos> {
    std::mem::take(&mut *queue.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn drain(state: &mut State) {
    let (placed, smelted) = (take(&PLACED), take(&SMELTED));
    for _ in 0..std::mem::take(&mut *KILLED.lock().unwrap_or_else(|e| e.into_inner())) {
        state.evolution.today.killed(&state.rules);
    }
    if placed.is_empty() && smelted.is_empty() {
        return;
    }
    let claims: Vec<Claim> = state.camps.iter().map(Claim::of).collect();
    for at in placed {
        if claimed_by(&claims, at).is_some() {
            state.evolution.today.placed(&state.rules, at);
        }
    }
    for at in smelted {
        if claimed_by(&claims, at).is_some() {
            state.evolution.today.smelted(&state.rules);
        }
    }
}

pub fn reset() {
    take(&PLACED);
    take(&SMELTED);
    *KILLED.lock().unwrap_or_else(|e| e.into_inner()) = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wild_vanilla_extras_do_not_count_for_evolution() {
        for kind in ["minecraft:witch", "minecraft:evoker", "minecraft:ravager"] {
            assert!(!counts_for_evolution(kind, false), "wild {kind}");
            assert!(counts_for_evolution(kind, true), "raider {kind}");
        }
        assert!(counts_for_evolution("foundry_settlements:barbarian", false));
        assert!(!counts_for_evolution("minecraft:zombie", true));
    }
}
